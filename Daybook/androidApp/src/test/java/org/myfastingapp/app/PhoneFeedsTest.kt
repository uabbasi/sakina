package org.myfastingapp.app

import java.time.ZoneId
import kotlin.test.*
import org.junit.Test
import org.myfastingapp.app.data.*

class PhoneFeedsTest {
    @Test fun markdownQuotesKeepSourceAndFirstLine() {
        val quotes = markdownQuotes("Reading.md", "# Reading\n> First line\n> Second line\n\n> Another quote")
        assertEquals(listOf("First line\nSecond line", "Another quote"), quotes.map { it.text })
        assertEquals("Reading.md · line 5", quotes.last().credit)
    }

    @Test fun onlySelectedHttpsSourcesCanOpenHeadlines() {
        val rss = "<rss><channel><item><title>A &amp; B</title><link>https://example.org/story</link></item><item><title>Local</title><link>file:///tmp/text</link></item></channel></rss>"
        assertEquals(listOf(Headline("A & B", "https://example.org/story")), readHeadlines(rss))
        val atom = """<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>Report</title><link rel="alternate" href="https://example.org/report"/></entry></feed>"""
        assertEquals("Report", readHeadlines(atom).single().title)
        assertFailsWith<IllegalArgumentException> { readHeadlines("<!DOCTYPE rss><rss/>") }
    }

    @Test fun calendarPermissionsAreBoundToSelectedProvider() {
        assertEquals("https://trello.com/calendar/example/board.ics", calendarAddress("Trello", "webcal://trello.com/calendar/example/board.ics"))
        assertNull(calendarAddress("Trello", "https://trello.com.example.org/calendar/example/board.ics"))
        assertNull(calendarAddress("Canvas", "https://school.example.org/login?token=abc"))
        val canvas = "https://school.example.org/feeds/calendars/user_abc.ics"
        assertEquals(canvas, calendarAddress("Canvas", canvas))
        assertNull(calendarAddress("Canvas", canvas + "?extra=true"))
    }

    @Test fun cardsAndAssignmentsKeepLocalDayAndIgnoreAlarms() {
        val sample = """BEGIN:VCALENDAR
            |BEGIN:VEVENT
            |UID:event-assignment-18
            |SUMMARY:Plan the field
            |  trip
            |DTSTART;VALUE=DATE:20311002
            |BEGIN:VALARM
            |SUMMARY:Other text
            |END:VALARM
            |END:VEVENT
            |BEGIN:VEVENT
            |UID:other
            |SUMMARY:Cancelled item
            |STATUS:CANCELLED
            |DTSTART:20311002T123000Z
            |END:VEVENT
            |END:VCALENDAR""".trimMargin()
        for (provider in listOf("Trello", "Canvas")) {
            val event = calendarEvents(sample, provider, ZoneId.of("America/Los_Angeles")).single()
            assertEquals("Plan the field trip", event.title)
            assertTrue(event.allDay)
        }
        assertFailsWith<IllegalArgumentException> { calendarEvents("<html>sign in</html>", "Canvas") }
    }

    @Test fun appleTaskMarkdownRoundTripsAndIgnoresCodeBlocks() {
        val task = PhoneTask("d5b2c845-0df5-4ba6-b839-767b7768fa74", "Draft plan", true)
        val md = tasksMarkdown(listOf(task))
        assertEquals(listOf(task), tasksFromMarkdown(md))
        assertEquals(listOf(task), tasksFromMarkdown("~~~\n" + md + "~~~\n" + md))
        assertFailsWith<IllegalArgumentException> { tasksFromMarkdown(md + md) }
        assertFalse(validTaskTitle("A\nB"))
        assertFalse(validTaskTitle("A <!-- sakina-task:"))
    }
}
