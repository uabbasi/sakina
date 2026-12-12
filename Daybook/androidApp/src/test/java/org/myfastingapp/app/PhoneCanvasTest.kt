package org.myfastingapp.app

import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlin.test.*
import kotlinx.serialization.json.Json
import org.junit.Test
import org.myfastingapp.app.data.*
import org.myfastingapp.app.ui.eventDueText

class PhoneCanvasTest {
    private val feed = "https://school.example.edu/feeds/calendars/user_fixture.ics"
    private val school = "https://school.example.edu"
    private val zone = ZoneOffset.UTC
    private val day = LocalDate.of(2031, 6, 13)
    private fun time(hour: Int, minute: Int = 0) = day.atTime(hour, minute).toInstant(zone).toEpochMilli()
    private fun target(course: Int, id: Int) = "$school/calendar?include_contexts=course_$course&month=06&year=2031#assignment_$id"
    private fun event(uid: String, title: String, url: String?, date: String = "DTSTART:20310613T140000Z", extra: String = "") =
        listOfNotNull("BEGIN:VEVENT", "UID:$uid", "SUMMARY:$title", date, url?.let { "URL:$it" }, extra, "END:VEVENT").joinToString("\r\n")
    private fun read(vararg rows: String) = readIn(zone, *rows)
    private fun readIn(zone: ZoneId, vararg rows: String) = calendarEvents(
        listOf("BEGIN:VCALENDAR", "VERSION:2.0", *rows, "END:VCALENDAR").joinToString("\r\n"), "Canvas", zone, feed)

    @Test fun selectedCourseUsesSchoolLinksWithOverridesAndSubAssignments() {
        val base = event("event-assignment-101", "Old title [Field 1]", target(5, 101))
        val override = event("event-assignment-override-611", "Read the wa\r\n ter report\\, part two [Field 1]", target(5, 101),
            "DTSTART;TZID=UTC:20310613T150000", "BEGIN:VALARM\r\nSUMMARY:Wrong title\r\nEND:VALARM")
        val child = event("event-sub-assignment-701", "Attach map [Field 1]", target(5, 101), "DTSTART;VALUE=DATE:20310613")
        val other = event("event-assignment-222", "Draft outline [Field 2]", target(9, 222))
        val past = event("event-assignment-100", "Archived [Field 1]", target(5, 100), "DTSTART:20310613T080000Z")
        for (rows in listOf(read(base, override, child, other, past), read(override, base, other, child, past))) {
            val cache = CalendarFeed(feed, rows, 0, 5L)
            val assignments = cache.upcomingCanvas(time(12), zone)
            assertEquals(listOf("Read the water report, part two", "Attach map"), assignments.map { it.title })
            assertTrue(assignments.all { it.canvas?.assignmentUrl(feed) == "$school/courses/5/assignments/101" })
            assertEquals(listOf("Draft outline"), cache.copy(selectedCourse = 9L).upcomingCanvas(time(12), zone).map { it.title })
            assertEquals(setOf("Field 1", "Field 2"), rows.mapNotNull { it.canvas?.courseName }.toSet())
        }
    }

    @Test fun onlyUnambiguousSameOriginCanvasMetadataCanOpenAnAssignment() {
        val good = target(5, 101)
        for (bad in listOf(
            good.replace(school, "https://foreign.example.edu"), good.replace(school, "https://user@school.example.edu"),
            good.replace(school, "$school:8443"), good.replace("https:", "http:"), good.replace("/calendar", "/other"),
            good.replace("06&", "15&"), good.replace("year=2031", "year=2031&extra=value"), good.replace("year=2031", "month=06"),
            good.replace("#assignment_101", "#assignment_102"), good.replace("course_5", "course_%35")
        )) {
            val rows = read(event("event-assignment-101", "Lab report [Course]", bad))
            assertEquals("Lab report [Course]", rows.single().title, bad)
            assertNull(rows.single().canvas, bad)
            assertFalse(Json.encodeToString(rows).contains(bad))
            val selected = CalendarFeed(feed, rows, 0L, 5L)
            assertTrue(selected.upcomingCanvas(time(9), zone).isEmpty())
            assertNull(canvasStudy(selected, time(9), zone, emptyList(), true, emptyList()))
        }
        for (bad in listOf(
            event("event-assignment-101", "Lab report [Course]", good, extra = "STATUS:CANCELLED"),
            event("event-assignment-101", "Conflicting identity", good, extra = "UID:event-assignment-301"),
            event("event-assignment-101", "Wrong date [Course]", good, "DTSTART;TZID=UTC:20310230T120000"),
            event("event-calendar-event-101", "Office hours [Course]", good)
        )) assertTrue(read(bad).isEmpty())
        assertFailsWith<IllegalArgumentException> { read("BEGIN:VTODO\r\nEND:VEVENT") }
        for (row in listOf(
            event("event-assignment-101", "Printable assignment", null),
            event("event-assignment-101", "No course suffix", good),
            event("event-assignment-101", "Repeated link [Course]", good, extra = "URL:$good"),
            event("event-assignment-101", "Older item [Course]", good, "DTSTART:20310613T140000")
        )) {
            val cache = CalendarFeed(feed, read(row), 0L)
            assertNull(cache.upcomingCanvas(time(9), zone).single().canvas)
            assertTrue(cache.copy(selectedCourse = 5).upcomingCanvas(time(9), zone).isEmpty())
        }
    }

    @Test fun savedLegacyFeedKeepsItsItemsAndNewSelectionSurvivesStorage() {
        val old = """{"calendars":{"Canvas":{"url":"$feed","readAt":1,"events":[{"id":"event-assignment-101","title":"Stored item","at":1,"allDay":false}]}}}"""
        val cached = Json.decodeFromString<FeedState>(old).calendars.getValue("Canvas")
        assertNull(cached.selectedCourse)
        assertEquals("Stored item", cached.upcomingCanvas(0, zone).single().title)
        assertNull(cached.events.single().canvas)
        val oldAllDay = Json.decodeFromString<FeedEvent>("""{"id":"event-assignment-7","title":"Old date","at":0,"allDay":true}""")
        assertNull(oldAllDay.calendarDate)
        assertEquals(LocalDate.of(1970, 1, 1), oldAllDay.dueDate(zone))
        val updated = cached.copy(selectedCourse = 5L, events = read(event("event-assignment-101", "Fresh item [Field]", target(5, 101))))
        assertEquals(updated, Json.decodeFromString<CalendarFeed>(Json.encodeToString(updated)))
    }

    @Test fun allDayDatesRemainOnTheCanvasDateAcrossZonesAndWhenReloaded() {
        val importedZone = ZoneId.of("Asia/Tokyo")
        val currentZone = ZoneId.of("America/Los_Angeles")
        val older = event("event-assignment-30", "Legacy plain assignment", null, "DTSTART;VALUE=DATE:20310613")
        val verified = event("event-assignment-31", "Read chapter [Lab]", target(5, 31), "DTSTART;VALUE=DATE:20310613")
        val feedRows = CalendarFeed(feed, readIn(importedZone, older, verified), 0L)
        val cached = Json.decodeFromString<CalendarFeed>(Json.encodeToString(feedRows))
        fun at(date: LocalDate, hour: Int) = date.atTime(hour, 0).atZone(currentZone).toInstant().toEpochMilli()
        val onDueDate = at(day, 13)
        val dueLabel = day.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM))
        for (item in cached.upcomingCanvas(onDueDate, currentZone)) {
            assertEquals("2031-06-13", item.calendarDate)
            assertEquals(dueLabel, eventDueText(item, currentZone))
        }
        assertEquals(2, cached.upcomingCanvas(at(day, 23), currentZone).size)
        assertTrue(cached.upcomingCanvas(at(day.plusDays(1), 0), currentZone).isEmpty())
        val selected = cached.copy(selectedCourse = 5)
        assertEquals(onDueDate, canvasStudy(selected, onDueDate, currentZone, emptyList(), true, emptyList())?.slot?.start)
        val outside = assertNotNull(canvasStudy(selected, at(day.minusDays(8), 13), currentZone, emptyList(), true, emptyList()))
        assertTrue(outside.outsideWeek)
        assertNull(outside.slot)
        assertNotNull(canvasStudy(selected, at(day.minusDays(7), 13), currentZone, emptyList(), true, emptyList())?.slot)
    }

    @Test fun studyRequiresActualCoverageAndFinishesBeforeItsSourcedDeadline() {
        val first = event("event-assignment-10", "Start worksheet [Lab]", target(5, 10), "DTSTART:20310613T100500Z")
        val second = event("event-assignment-20", "Read chapter [Lab]", target(5, 20))
        val rows = CalendarFeed(feed, read(first, second), time(8), 5L)
        val events = listOf(AgendaEvent("class", "Class", time(9), time(10)))
        val saved = listOf(DayBlock("other", time(10), time(10, 20)))
        val offline = assertNotNull(canvasStudy(rows, time(9), zone, events, false, saved))
        assertEquals("Start worksheet", offline.assignment.title)
        assertNull(offline.slot)
        val actual = assertNotNull(canvasStudy(rows, time(9), zone, events, true, saved))
        assertEquals("Read chapter", actual.assignment.title)
        assertEquals("Lab", actual.assignment.canvas?.courseName)
        assertEquals(time(10, 20), actual.slot?.start)
        assertEquals(time(10, 35), actual.slot?.end)
        val full = listOf(AgendaEvent("out", "Away", time(0), time(23), allDay = true))
        assertNull(canvasStudy(rows, time(9), zone, full, true, emptyList())?.slot)
        assertNull(canvasStudy(rows.copy(selectedCourse = null), time(9), zone, events, true, saved))
        assertNull(canvasStudy(rows, time(16), zone, emptyList(), true, saved))
    }
}
