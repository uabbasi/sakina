package io.abbasi.daybook.mood.ui

import io.abbasi.daybook.mood.DEFAULT_MOODS
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.MoodState
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlinx.datetime.LocalDate
import kotlinx.datetime.LocalDateTime

/** Which sheet a tap on Today's week strip opens (MOOD_SPEC §3.3, §3.5). */
class MoodSheetsTest {
    private val thursday = LocalDate(2026, 10, 1)

    private fun state(now: LocalDateTime, vararg dates: String) = MoodState(
        now, MoodPrefs(enabled = true), DEFAULT_MOODS, emptyList(), emptyList(), emptyList(),
        dates.mapIndexed { i, d -> MoodEntry(uid = "e$i", date = d, minuteOfDay = 1200, moodUid = "mood-4") },
    )

    private fun tap(state: MoodState, date: LocalDate) = MoodSheets().apply { showDay(state, date) }.open?.sheet

    @Test
    fun todayBeforeThreeAmWithAnEmptyYesterdayFilesUnderYesterday() {
        val at0130 = state(LocalDateTime(2026, 10, 1, 1, 30), "2026-09-29")
        assertEquals(MoodSheet.New(LocalDate(2026, 9, 30), 23 * 60 + 59), tap(at0130, thursday))
    }

    @Test
    fun todayBeforeThreeAmWithYesterdayLoggedIsTodayNow() {
        val at0130 = state(LocalDateTime(2026, 10, 1, 1, 30), "2026-09-30")
        assertEquals(MoodSheet.New(thursday, 90), tap(at0130, thursday))
    }

    @Test
    fun todayInTheEveningIsTodayNow() {
        assertEquals(MoodSheet.New(thursday, 21 * 60 + 30), tap(state(LocalDateTime(2026, 10, 1, 21, 30)), thursday))
    }

    @Test
    fun aDayWithEntriesOpensThemAPastDayOpensAtNinePmAndTheFutureNothing() {
        val s = state(LocalDateTime(2026, 10, 1, 21, 30), "2026-09-28")
        assertEquals(MoodSheet.Day(LocalDate(2026, 9, 28)), tap(s, LocalDate(2026, 9, 28)))
        assertEquals(MoodSheet.New(LocalDate(2026, 9, 29), 21 * 60), tap(s, LocalDate(2026, 9, 29)))
        assertNull(tap(s, LocalDate(2026, 10, 2)))
    }

    @Test
    fun logsWeekMoodCountsDaysUpToToday() {
        val s = state(LocalDateTime(2026, 10, 1, 21, 30), "2026-09-28", "2026-10-01").let { st ->
            st.copy(entries = st.entries + MoodEntry(uid = "ahead", date = "2026-10-03", minuteOfDay = 1200, moodUid = "mood-1"))
        }
        assertEquals("good", s.weekMood(LocalDate(2026, 9, 28))) // Saturday's awful, dated ahead, doesn't count yet
        assertNull(s.weekMood(LocalDate(2026, 10, 5)))
    }
}
