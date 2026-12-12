package io.abbasi.daybook.mood.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import io.abbasi.daybook.mood.LEVEL_NAMES
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.PAST_DAY_MINUTE
import io.abbasi.daybook.mood.nearestLevel
import kotlinx.datetime.DatePeriod
import kotlinx.datetime.LocalDate
import kotlinx.datetime.minus
import kotlinx.datetime.plus

/** A mood sheet, opened over whichever tab is showing (MOOD_SPEC §3.2–3.3). */
sealed interface MoodSheet {
    /** A new entry at [date] and [minuteOfDay]. With [level] it opens at step 2 with that face already chosen. */
    data class New(val date: LocalDate, val minuteOfDay: Int, val level: Int? = null) : MoodSheet

    /** An existing entry, at step 2 with its values. */
    data class Edit(val uid: String) : MoodSheet

    /** A day's entries, each opening its edit, with "+ Add another". */
    data class Day(val date: LocalDate) : MoodSheet
}

/**
 * The picker for an entry's date and time. The app passes its existing date and time wheels, which open over the
 * sheet and report the chosen local date and minute of day.
 */
typealias DateTimePicker = @Composable (title: String, date: LocalDate, minuteOfDay: Int, onPicked: (LocalDate, Int) -> Unit, onDismiss: () -> Unit) -> Unit

/** Which mood sheet is open. One per app, remembered where the tabs are, so Today and the MOOD tab share it. */
@Stable
class MoodSheets {
    internal var open: Open? by mutableStateOf(null)
        private set
    private var opened = 0

    /** The group the inline Add last put an activity in, for the next "in Hobbies ▾". */
    internal var lastAddGroup: String? = null

    fun show(sheet: MoodSheet) {
        open = Open(sheet, draft = null, error = null, key = ++opened)
    }

    /** A failed save: the sheet comes back with everything in it and the line. */
    internal fun reopen(sheet: MoodSheet, draft: Draft, error: String) {
        open = Open(sheet, draft, error, key = ++opened)
    }

    internal fun close(key: Int) {
        if (open?.key == key) open = null
    }

    internal data class Open(val sheet: MoodSheet, val draft: Draft?, val error: String?, val key: Int)
}

@Composable
fun rememberMoodSheets(): MoodSheets = remember { MoodSheets() }

/** Draws the open mood sheet, if any. Place it once, over the tabs. */
@Composable
fun MoodSheetHost(sheets: MoodSheets, viewModel: MoodViewModel, state: MoodState, pickDateTime: DateTimePicker) {
    val open = sheets.open ?: return
    key(open.key) {
        when (val sheet = open.sheet) {
            is MoodSheet.Day -> DaySheet(sheet.date, state, sheets, onDismiss = { sheets.close(open.key) })
            else -> EntrySheet(open, state, viewModel, sheets, pickDateTime)
        }
    }
}

/**
 * A tap on a day (Today's week strip): its entries if it has any, else step 1 for it. An empty today opens where the
 * MOOD tab's faces save, by the 3:00 AM rule (yesterday at 11:59 PM before 3:00 AM when yesterday is empty, else
 * now); a past day opens at 9:00 PM. A future day opens nothing.
 */
fun MoodSheets.showDay(state: MoodState, date: LocalDate) {
    when {
        date > state.today -> Unit
        state.entries.any { it.date == date.toString() } -> show(MoodSheet.Day(date))
        date == state.today -> show(MoodSheet.New(state.slot.date, state.slot.minuteOfDay))
        else -> show(MoodSheet.New(date, PAST_DAY_MINUTE))
    }
}

/** Today's "YESTERDAY IS STILL OPEN · ADD IT": step 1 for yesterday. */
fun MoodSheets.showYesterday(state: MoodState) = show(MoodSheet.New(state.today.minus(DatePeriod(days = 1)), PAST_DAY_MINUTE))

/** The word for a day's mood ("good"), or null when the day has no entry. */
fun MoodState.moodWord(date: LocalDate): String? = moodByDay[date]?.let { LEVEL_NAMES[nearestLevel(it)] }

/** The level whose color a day takes, or null when it has no entry. */
fun MoodState.dayLevel(date: LocalDate): Int? = moodByDay[date]?.let(::nearestLevel)

/**
 * Log's week label, right side: "good", the level the mean of the week's day moods up to today comes nearest to (an
 * entry dated ahead of the phone's clock doesn't count yet); null for a week with no entries.
 */
fun MoodState.weekMood(monday: LocalDate): String? {
    val days = (0..6).map { monday.plus(DatePeriod(days = it)) }.filter { it <= today }.mapNotNull { moodByDay[it] }
    if (days.isEmpty()) return null
    val average = days.average()
    return LEVEL_NAMES.getValue(nearestLevel(average))
}
