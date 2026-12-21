package io.abbasi.sakina.rune

import android.database.MatrixCursor
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Events
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class CalendarReaderTest {
    private val zone = ZoneId.of("America/New_York")
    private val day = LocalDate.parse("2026-03-08")
    private val start = day.atStartOfDay(zone).toInstant().toEpochMilli()
    private val end = day.plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
    private val utcStart = day.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    private val utcEnd = day.plusDays(1).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()

    private fun query(events: MatrixCursor.() -> Unit = {}) = CalendarQuery { uri, columns, selection, _ ->
        val cursor = MatrixCursor(columns)
        if (uri == Calendars.CONTENT_URI) {
            assertTrue(selection.contains(Calendars.SYNC_EVENTS) && selection.contains(Calendars.VISIBLE))
            cursor.addRow(arrayOf<Any?>(3L))
        } else {
            assertEquals(listOf(utcStart.toString(), end.toString()), uri.pathSegments.takeLast(2))
            cursor.events()
        }
        cursor
    }

    @Test fun revokingPermissionDropsAnInFlightQueryAndDeniedAccessReadsNothing() {
        val never = CalendarQuery { _, _, _, _ -> throw AssertionError("No read before consent") }
        var checked = 0
        assertNull(readDay(never, { false }, zone, day))
        assertNull(readDay(query(), { ++checked < 3 }, zone, day))
        assertEquals(3, checked)
        assertNull(readDay(CalendarQuery { _, _, _, _ -> throw SecurityException() }, { true }, zone, day))
    }

    @Test fun emptyDayHasCoverageOnlyWhenAVisibleCalendarWasRead() {
        val none = CalendarQuery { _, columns, _, _ -> MatrixCursor(columns) }
        assertEquals("NO_CALENDARS", readDay(none, { true }, zone, day))
        assertNull(readDay(CalendarQuery { _, _, _, _ -> null }, { true }, zone, day))
        val empty = JSONObject(requireNotNull(readDay(query(), { true }, zone, day)))
        assertEquals(day.toString(), empty.getString("date"))
        assertEquals(zone.id, empty.getString("zone"))
        assertEquals(0, empty.getJSONArray("events").length())
    }

    @Test fun instanceFilteringKeepsBusyIntervalsAndConvertsUtcAllDayEventsAcrossDst() {
        val source = query {
            addRow(arrayOf<Any?>(1L, "All day", utcStart, utcEnd, 1, 0, 0, 0, 3L))
            addRow(arrayOf<Any?>(2L, null, start - 500, start + 500, 0, Events.AVAILABILITY_FREE, 0, 0, 3L))
            addRow(arrayOf<Any?>(3L, "Busy", start, end, 0, 0, 0, 0, 3L))
            addRow(arrayOf<Any?>(4L, "Private", start, end, 0, 0, 0, 0, 4L))
            addRow(arrayOf<Any?>(5L, "Cancelled", start, end, 0, 0, 0, Events.STATUS_CANCELED, 3L))
            addRow(arrayOf<Any?>(6L, "Declined", start, end, 0, 0, Attendees.ATTENDEE_STATUS_DECLINED, 0, 3L))
            addRow(arrayOf<Any?>(7L, "Yesterday", start - 100, start, 0, 0, 0, 0, 3L))
            addRow(arrayOf<Any?>(8L, "Tomorrow", end, end + 100, 0, 0, 0, 0, 3L))
        }
        val events = JSONObject(requireNotNull(readDay(source, { true }, zone, day))).getJSONArray("events")
        assertEquals(3, events.length())
        assertEquals(23 * 3600000L, end - start)
        assertEquals(start, events.getJSONObject(0).getLong("start"))
        assertEquals(end, events.getJSONObject(0).getLong("end"))
        assertTrue(events.getJSONObject(0).getBoolean("all_day"))
        assertFalse(events.getJSONObject(1).getBoolean("busy"))
        assertEquals("Untitled event", events.getJSONObject(1).getString("title"))
        assertEquals("3@$start", events.getJSONObject(2).getString("id"))
    }
}
