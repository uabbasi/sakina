package io.abbasi.daybook.mood.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.PAST_DAY_MINUTE
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.importer.UNNAMED
import io.abbasi.daybook.mood.clockText
import io.abbasi.daybook.mood.facesLabel
import io.abbasi.daybook.mood.noteText
import kotlinx.datetime.LocalDate

// The MOOD tab's DAYS view (MOOD_SPEC §3.4) and the day sheet. CALENDAR and search come with MOOD3.

/**
 * The MOOD tab. [scrollToTop] goes up by one when MOOD is tapped again. [dayExtra] draws under a day's number in the
 * list: the app passes Log's phase ticks for a fast that started that day.
 */
@Composable
fun MoodTab(state: MoodState, sheets: MoodSheets, scrollToTop: Int, dayExtra: @Composable (LocalDate) -> Unit = {}) {
    val type = moodType()
    val list = rememberLazyListState()
    LaunchedEffect(scrollToTop) { if (scrollToTop > 0) list.animateScrollToItem(0) }
    val months = remember(state.entries, state.today) { pastMonths(state.entries, state.today) }

    LazyColumn(
        state = list,
        modifier = Modifier.fillMaxSize().testTag("mood-list"),
        contentPadding = PaddingValues(start = 22.dp, end = 22.dp, bottom = 24.dp),
    ) {
        item(key = "title") {
            Row(Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                BasicText("Mood", style = type.title, modifier = Modifier.weight(1f))
                QuietAction("Entry", onClick = { sheets.show(MoodSheet.New(state.slot.date, state.slot.minuteOfDay)) })
            }
        }
        item(key = "today") {
            Rule()
            TodaySlot(state, sheets)
            Rule()
        }
        if (state.loaded && state.entries.isEmpty()) {
            item(key = "empty") {
                BasicText("No entries yet. Your first one lands here.", style = type.text(14.sp, Mist.Muted), modifier = Modifier.padding(vertical = 28.dp))
            }
        }
        months.forEach { (label, days) ->
            item(key = "month-$label") {
                FitText(label, type.label, Modifier.fillMaxWidth().padding(top = 22.dp, bottom = 6.dp))
            }
            items(days, key = { it.first.toString() }) { (date, entries) ->
                Column(Modifier.animateItem(fadeInSpec = tween(700), placementSpec = null, fadeOutSpec = null)) {
                    DayRow(date, entries, state, sheets, dayExtra)
                    Rule()
                }
            }
        }
    }
}

internal fun grouped(n: Int): String = n.toString().reversed().chunked(3).joinToString(",").reversed()

/**
 * Every day but today (the today slot has it), newest first, under month labels: "SEPTEMBER", or "MAR 2020" in another
 * year. A day after today (the clock was moved, or the phone flew west) stays listed at the top, so it can be fixed.
 */
private fun pastMonths(entries: List<MoodEntry>, today: LocalDate): List<Pair<String, List<Pair<LocalDate, List<MoodEntry>>>>> =
    entries.filter { it.date != today.toString() }
        .groupBy { it.date }
        .map { (date, dayEntries) -> LocalDate.parse(date) to dayEntries }
        .groupBy { (date, _) -> if (date.year == today.year) date.month.name else "${date.month.name.take(3)} ${date.year}" }
        .toList()

@Composable
private fun Rule() = Box(Modifier.fillMaxWidth().height(1.dp).background(Mist.Rule))

/**
 * Today's block, one fixed height: the five faces while today is empty ("HOW'S YOUR DAY", or "HOW WAS YESTERDAY"
 * before 3:00 AM under the 3:00 AM rule), else the latest entry drawn like the list's rows, how many there are, and
 * "+ Add another". Both are always laid out, so the block is the taller of the two and nothing below it moves; only
 * the one showing takes taps or speaks. Before the first read neither shows, so a logged day never flashes faces.
 */
@Composable
private fun TodaySlot(state: MoodState, sheets: MoodSheets) {
    val logged = state.todayEntries.isNotEmpty()
    val facesOn = state.loaded && !logged
    val facesAlpha by animateFloatAsState(if (facesOn) 1f else 0f, tween(700), label = "today faces")
    val summaryAlpha by animateFloatAsState(if (logged) 1f else 0f, tween(700), label = "today summary")
    Box(Modifier.fillMaxWidth().padding(vertical = 14.dp).testTag("today-slot")) {
        TodayFaces(state, sheets, enabled = facesOn, Modifier.alpha(facesAlpha).then(if (facesOn) Modifier else Modifier.clearAndSetSemantics {}))
        TodaySummary(state, sheets, enabled = logged, Modifier.alpha(summaryAlpha).then(if (logged) Modifier else Modifier.clearAndSetSemantics {}))
    }
}

@Composable
private fun TodayFaces(state: MoodState, sheets: MoodSheets, enabled: Boolean, modifier: Modifier) {
    val type = moodType()
    val feedback = moodFeedback()
    Column(modifier.fillMaxWidth()) {
        FitText(facesLabel(state.slot, state.today), type.label)
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth()) {
            faceMoods(state).forEach { mood ->
                FaceButton(mood, state.prefs.palette, 44.dp, 13.sp, enabled = enabled, Modifier.weight(1f)) {
                    feedback.faceClick()
                    sheets.show(MoodSheet.New(state.slot.date, state.slot.minuteOfDay, mood.level))
                }
            }
        }
    }
}

/** Today's latest entry with the list's own day stamp and row layout, one line of activities, then the count and + Add another. */
@Composable
private fun TodaySummary(state: MoodState, sheets: MoodSheets, enabled: Boolean, modifier: Modifier) {
    val type = moodType()
    val latest = state.todayEntries.firstOrNull()
    val mood = latest?.let { state.moodByUid[it.moodUid] }
    val count = state.todayEntries.size
    Row(modifier.fillMaxWidth()) {
        Column(Modifier.width(46.dp)) {
            FitText("TODAY", type.label.copy(fontSize = 10.sp)) // one line: it shrinks at font scale 1.3 rather than wrap
            BasicText("${state.today.day}", style = type.text(26.sp, Mist.Ink, FontWeight.Light))
        }
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .then(if (enabled) Modifier.clickable(onClickLabel = "Open today's entries") { sheets.show(MoodSheet.Day(state.today)) } else Modifier)
                    .semantics(mergeDescendants = true) {},
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    MoodFace(mood?.level ?: 4, state.prefs.palette, 24.dp)
                    Spacer(Modifier.width(8.dp))
                    FitText(mood?.name.orEmpty(), type.text(21.sp), Modifier.weight(1f, fill = false))
                    Spacer(Modifier.width(8.dp))
                    BasicText(latest?.let { clockText(it.minuteOfDay) }.orEmpty(), style = type.text(12.sp, Mist.Muted), modifier = Modifier.padding(top = 4.dp))
                    if (latest?.favorite == true) {
                        Spacer(Modifier.width(6.dp))
                        Star(12.dp, Mist.Ink, filled = true, Modifier.semantics { contentDescription = "Favorite" })
                    }
                }
                // One line, so the slot's height never depends on the entry.
                FitText(latest?.let { e -> state.activitiesOf(e).joinToString(" · ") { it.name } }.orEmpty(), type.text(13.sp, Mist.Muted))
            }
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                FitText(if (count > 1) "$count entries today" else "", type.text(13.sp, Mist.Muted), Modifier.weight(1f))
                QuietAction("Add another", enabled = enabled, onClick = { sheets.show(MoodSheet.New(state.today, state.now.hour * 60 + state.now.minute)) })
            }
        }
    }
}

/** A day in the list: the day stamp (with [dayExtra] under its number), then that day's entries, newest first. */
@Composable
private fun DayRow(date: LocalDate, entries: List<MoodEntry>, state: MoodState, sheets: MoodSheets, dayExtra: @Composable (LocalDate) -> Unit) {
    val type = moodType()
    Row(Modifier.fillMaxWidth().padding(vertical = 12.dp)) {
        Column(Modifier.width(46.dp)) {
            BasicText(weekdayShort(date), style = type.label.copy(fontSize = 10.sp))
            BasicText("${date.day}", style = type.text(26.sp, Mist.Ink, FontWeight.Light))
            dayExtra(date)
        }
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            entries.forEach { entry -> EntryRow(entry, state) { sheets.show(MoodSheet.Edit(entry.uid)) } }
        }
    }
}

/** One entry: face, name, time and star; its activities (2 lines, then "+12 more"); its scales; its note. */
@Composable
internal fun EntryRow(entry: MoodEntry, state: MoodState, onClick: () -> Unit) {
    val type = moodType()
    val mood = state.moodByUid[entry.moodUid]
    Column(Modifier.fillMaxWidth().clickable(onClickLabel = "Edit entry", onClick = onClick).testTag("entry-${entry.uid}")) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            MoodFace(mood?.level ?: 3, state.prefs.palette, 24.dp)
            Spacer(Modifier.width(8.dp))
            BasicText(mood?.name.orEmpty(), style = type.text(21.sp))
            Spacer(Modifier.width(8.dp))
            BasicText(clockText(entry.minuteOfDay), style = type.text(12.sp, Mist.Muted), modifier = Modifier.padding(top = 4.dp))
            if (entry.favorite) {
                Spacer(Modifier.width(6.dp))
                Star(12.dp, Mist.Ink, filled = true, Modifier.semantics { contentDescription = "Favorite" })
            }
        }
        val names = state.activitiesOf(entry).map { it.name }
        if (names.isNotEmpty()) ActivityLine(names, type.text(13.sp, Mist.Muted))
        val scales = scalesLine(entry, state.scales)
        if (scales.isNotEmpty()) BasicText(scales, style = type.text(12.sp, Mist.Muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (entry.noteTitle.isNotEmpty()) {
            BasicText(entry.noteTitle, style = type.text(14.sp, Mist.Ink, FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
        }
        val note = remember(entry.noteHtml) { noteText(entry.noteHtml).replace('\n', ' ').trim() }
        if (note.isNotEmpty()) BasicText(note, style = type.text(14.sp, Mist.Ink), maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
    }
}

/** "Energy OK · Food Mixed · Stress 3", in scale order. */
internal fun scalesLine(entry: MoodEntry, scales: List<Scale>): String = scales.mapNotNull { scale ->
    val v = entry.scaleValues[scale.uid] ?: return@mapNotNull null
    val shown = when (scale.type) {
        Scale.TEXT -> scale.steps.getOrNull(v - 1)?.takeIf { it != UNNAMED } ?: "$v of ${scale.steps.size}" // never the word "unnamed"
        Scale.TIME -> minutesText(v)
        else -> "$v"
    }
    "${scale.name} $shown"
}.joinToString(" · ")

/** Activities joined by " · " over at most two lines, ending "+12 more" when they don't all fit. */
@Composable
private fun ActivityLine(names: List<String>, style: TextStyle) {
    val measurer = rememberTextMeasurer()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val width = constraints.maxWidth
        val text = remember(names, width, style) {
            fun candidate(k: Int) = names.take(k).joinToString(" · ") + if (k < names.size) " +${names.size - k} more" else ""
            fun fits(k: Int) = !measurer.measure(candidate(k), style, maxLines = 2, constraints = Constraints(maxWidth = width)).hasVisualOverflow
            if (fits(names.size)) {
                candidate(names.size)
            } else {
                var lo = 0
                var hi = names.size - 1
                while (lo < hi) {
                    val mid = (lo + hi + 1) / 2
                    if (fits(mid)) lo = mid else hi = mid - 1
                }
                candidate(lo)
            }
        }
        BasicText(text, style = style, maxLines = 2, overflow = TextOverflow.Ellipsis)
    }
}

/** A day's entries in a sheet, each opening its edit, then "+ Add another" (§3.3). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DaySheet(date: LocalDate, state: MoodState, sheets: MoodSheets, onDismiss: () -> Unit) {
    val type = moodType()
    val entries = state.entries.filter { it.date == date.toString() }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = Mist.Background,
        dragHandle = { BottomSheetDefaults.DragHandle(color = Mist.Rule) },
    ) {
        Column(
            Modifier
                .paperGrain()
                .verticalScroll(rememberScrollState())
                .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
        ) {
            FitText(dayName(date, state.today), type.title, Modifier.padding(top = 8.dp, bottom = 12.dp))
            Rule()
            entries.forEach { entry ->
                Box(Modifier.padding(vertical = 12.dp)) { EntryRow(entry, state) { sheets.show(MoodSheet.Edit(entry.uid)) } }
                Rule()
            }
            QuietAction("Add another", onClick = {
                val minute = if (date == state.today) state.now.hour * 60 + state.now.minute else PAST_DAY_MINUTE
                sheets.show(MoodSheet.New(date, minute))
            }, modifier = Modifier.padding(top = 8.dp))
        }
    }
}

/** Today's week strip under a weekday (A1, §3.5): the day's mood, an outline for an open past day or today, or nothing ahead. */
@Composable
fun WeekMoodSquare(state: MoodState, date: LocalDate, modifier: Modifier = Modifier) {
    val level = state.dayLevel(date)
    when {
        date > state.today -> MoodSquare(null, 10.dp, modifier) // even with an entry dated ahead of the phone's clock
        level != null -> MoodSquare(moodColor(level, state.prefs.palette), 10.dp, modifier)
        date == state.today -> MoodSquare(null, 10.dp, modifier, outline = 1.5.dp to Mist.Ink)
        else -> MoodSquare(null, 10.dp, modifier, outline = 1.dp to Mist.Rule)
    }
}

/** Log's fast rows: an 8 dp square for the mood of the day a fast started; nothing for a day with no entry (§3.6). */
@Composable
fun LogMoodSquare(state: MoodState, date: LocalDate, modifier: Modifier = Modifier) {
    val level = state.dayLevel(date) ?: return
    MoodSquare(moodColor(level, state.prefs.palette), 8.dp, modifier)
}

/** Today's label slot when yesterday is open: "YESTERDAY IS STILL OPEN · ADD IT", ADD IT in ink. */
@Composable
fun YesterdayOpenLine(onClick: () -> Unit, modifier: Modifier = Modifier) {
    val type = moodType()
    FitText(yesterdayLine(), type.label, modifier.clickable(onClickLabel = "Add yesterday's entry", onClick = onClick))
}
