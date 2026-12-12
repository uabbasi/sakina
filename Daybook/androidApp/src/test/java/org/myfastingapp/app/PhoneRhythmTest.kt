package org.myfastingapp.app

import java.time.LocalDate
import java.time.ZoneId
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.serialization.json.Json
import org.junit.Test
import org.myfastingapp.app.data.*

class PhoneRhythmTest {
    private val zone = ZoneId.of("America/Los_Angeles")
    private val day = LocalDate.of(2026, 3, 8)
    private val empty = RhythmChoices(day.toString())
    private fun at(h: Int, m: Int = 0) = day.atTime(h, m).atZone(zone).toInstant().toEpochMilli()
    private fun busy(id: String, start: Long, end: Long) = AgendaEvent(id, id, start, end)
    private val tasks = listOf(
        PhoneTask("open", "Water plants"), PhoneTask("next", "Prepare slides due on 2026-03-09"),
        PhoneTask("done", "Finished due 2026-03-06", done = true), PhoneTask("today", "Call Sam 📅2026-03-08"),
        PhoneTask("late", "File form due: 2026-03-07"),
    )

    @Test fun interpretsOnlyValidExplicitDayDeadlines() {
        for (name in listOf("Read 2026-03-07 memo", "Pay due 2026-02-30", "Read due 2026-03-07 at noon", "Buy due 2026-03-070", "Pay due 2026-03-07T13:00"))
            assertEquals(DayTask("id", name, null), PhoneTask("id", name).dayTask())
        assertEquals(DayTask("id", "Pick up books", day), PhoneTask("id", "Pick up books DUE ON: 2026-03-08").dayTask())
    }

    @Test fun currentCommitmentAndOverdueAreVisibleWithoutAssumingAvailability() {
        val ongoing = busy("Workshop", at(8), at(10))
        val next = busy("Check-in", at(13), at(14))
        val day = planPhoneDay(at(9), zone, listOf(next, ongoing), tasks, false, empty)
        assertEquals(ongoing, day.commitment)
        assertEquals(listOf("late", "today"), day.due.map { it.id })
        assertEquals("late", day.firstTask?.id)
        assertNull(day.step)
        val personal = empty.copy(untimed = setOf("late"))
        assertEquals("today", planPhoneDay(at(9), zone, listOf(ongoing), tasks, true, personal).step?.task?.id)
    }

    @Test fun locatesRealGapAroundOverlappingEventsAndSavedPlans() {
        val events = listOf(busy("A", at(8), at(10)), busy("B", at(9, 55), at(10, 10)), busy("Harbor", at(11), at(12)))
        val step = planPhoneDay(at(9), zone, events, tasks, true, empty).step!!
        assertEquals(at(10, 10), step.start)
        assertEquals(at(10, 25), step.end)
        assertTrue(step.reason.contains("Harbor"))
        assertTrue(step.reason.contains("overdue"))
        val accepted = empty.add(step)
        assertEquals(accepted, accepted.add(step))
        val second = planPhoneDay(at(9), zone, events, tasks, true, accepted).step!!
        assertEquals("today", second.task.id)
        assertEquals(step.end, second.start)
        assertEquals(accepted, accepted.add(second.copy(start = step.start)))
        val dismissed = accepted.copy(dismissed = setOf(second.task.id))
        assertEquals("next", planPhoneDay(at(9), zone, events, tasks, true, dismissed).step?.task?.id)
        val serialized = Json.encodeToString(dismissed)
        assertEquals(dismissed, readChoices(serialized, day))
        assertEquals(RhythmChoices(day.plusDays(1).toString()), readChoices(serialized, day.plusDays(1)))
    }

    @Test fun respectsPlanningWindowWholeMinutesAllDayAndFreeEvents() {
        val allDay = busy("Day off", at(0), day.plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()).copy(allDay = true)
        assertNull(planPhoneDay(at(10), zone, listOf(allDay), tasks, true, empty).step)
        assertNull(planPhoneDay(at(16, 45) + 1, zone, emptyList(), tasks, true, empty).step)
        val result = planPhoneDay(at(8), zone, listOf(allDay.copy(busy = false)), tasks, true, empty)
        assertEquals(at(9), result.step?.start)
        assertNull(result.commitment)
        assertEquals(at(9, 1), planPhoneDay(at(9) + 1, zone, emptyList(), tasks, true, empty).step?.start)
    }

    @Test fun meetingPrepCitesRelatedContentAndSkipsGenericMeetings() {
        val notes = listOf(
            PhoneNote("1", "Harbor workshop.md", "# Agenda\nPrint twelve handouts."),
            PhoneNote("2", "Decisions.md", "Refresh the website.\nHarbor check-in starts outside."),
            PhoneNote("3", "Other workshop.md", "The weekly team meeting moved."),
        )
        assertEquals(listOf(Passage("Harbor workshop.md", 2, "Print twelve handouts."), Passage("Decisions.md", 2, "Harbor check-in starts outside.")),
            meetingPassages("Harbor workshop", notes).map { it.passage })
        assertTrue(meetingPassages("Weekly team meeting", notes).isEmpty())
    }
}
