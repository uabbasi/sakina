package org.myfastingapp.app.ui

import android.Manifest
import android.app.TimePickerDialog
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.provider.CalendarContract.Calendars
import android.provider.CalendarContract.Attendees
import android.provider.CalendarContract.Events
import android.provider.CalendarContract.Instances
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Checkbox
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillDialog
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButton
import java.io.IOException
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.*

private val clockFormat = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)
private fun dayClock(millis: Long, zone: ZoneId) = Instant.ofEpochMilli(millis).atZone(zone).format(clockFormat)
internal data class CalendarDay(val events: List<AgendaEvent> = emptyList(), val covered: Boolean = false, val message: String = "")

internal fun readCalendar(context: Context, date: LocalDate, zone: ZoneId): CalendarDay {
    val selected: Set<Long> = context.contentResolver.query(Calendars.CONTENT_URI, arrayOf(Calendars._ID),
        "${Calendars.VISIBLE}=1 AND ${Calendars.SYNC_EVENTS}=1", null, null)?.use { rows ->
        buildSet<Long> { while (rows.moveToNext()) add(rows.getLong(0)) }
    } ?: return CalendarDay(message = "Couldn't open your phone calendar.")
    if (selected.isEmpty()) return CalendarDay(message = "Choose a visible calendar in your calendar app to find available times.")
    val start = date.atStartOfDay(zone).toInstant().toEpochMilli()
    val end = date.plusDays(1).atStartOfDay(zone).toInstant().toEpochMilli()
    val utcStart = date.atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    val utcEnd = date.plusDays(1).atStartOfDay(ZoneOffset.UTC).toInstant().toEpochMilli()
    val uri = Instances.CONTENT_URI.buildUpon()
    ContentUris.appendId(uri, minOf(start, utcStart))
    ContentUris.appendId(uri, maxOf(end, utcEnd))
    val cols = arrayOf(Instances.EVENT_ID, Instances.TITLE, Instances.BEGIN, Instances.END, Instances.ALL_DAY, Instances.AVAILABILITY, Instances.SELF_ATTENDEE_STATUS, Instances.STATUS, Instances.CALENDAR_ID)
    return context.contentResolver.query(uri.build(), cols, "${Instances.VISIBLE}=1", null, "${Instances.BEGIN} ASC")?.use { rows ->
        val events = buildList {
            while (rows.moveToNext()) {
                if (rows.getLong(8) !in selected) continue
                if (rows.getInt(6) == Attendees.ATTENDEE_STATUS_DECLINED || rows.getInt(7) == Events.STATUS_CANCELED) continue
                val allDay = rows.getInt(4) != 0
                val from = rows.getLong(2)
                val to = rows.getLong(3)
                if (from >= (if (allDay) utcEnd else end) || to <= (if (allDay) utcStart else start)) continue
                add(AgendaEvent("${rows.getLong(0)}@$from", rows.getString(1) ?: "Untitled event",
                    if (allDay) start else from, if (allDay) end else to, rows.getInt(5) != Events.AVAILABILITY_FREE, allDay))
            }
        }
        CalendarDay(events, covered = true)
    } ?: CalendarDay(message = "Couldn't open your phone calendar.")
}

@Composable
internal fun SakinaAgenda(date: LocalDate, now: Long, tasks: List<PhoneTask>, example: Boolean, setExample: (Boolean) -> Unit, showMessage: (String) -> Unit) {
    val context = LocalContext.current
    val store = remember(context) { PhoneRhythm(context) }
    val savedOptions by store.settings.collectAsStateWithLifecycle(initialValue = null)
    val options = savedOptions ?: return
    val scope = rememberCoroutineScope()
    fun save(action: suspend () -> Unit) { scope.launch { try { action() } catch (_: IOException) { showMessage("Today's settings couldn't be saved. Try again.") } } }
    var stage by rememberSaveable { mutableIntStateOf(1) }
    var editing by rememberSaveable { mutableStateOf(false) }
    val zone = ZoneId.systemDefault()
    val permission = Manifest.permission.READ_CALENDAR
    var allowed by remember { mutableStateOf(false) }
    var declined by rememberSaveable { mutableStateOf(false) }
    var revision by remember { mutableIntStateOf(0) }
    val request = rememberLauncherForActivityResult(RequestPermission()) { granted ->
        allowed = granted
        declined = !granted
        if (granted) save { store.update { it.copy(calendar = true) } }
    }
    LifecycleResumeEffect(Unit) {
        allowed = ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
        revision++
        onPauseOrDispose { }
    }
    val canRead = !example && options.calendar && allowed
    var phoneDay by remember(canRead, date, zone, revision) { mutableStateOf(CalendarDay()) }
    LaunchedEffect(canRead, date, zone, revision, now / 60_000) {
        if (canRead) phoneDay = try { withContext(Dispatchers.IO) { readCalendar(context, date, zone) } }
            catch (e: CancellationException) { throw e }
            catch (_: SecurityException) { allowed = false; CalendarDay() }
            catch (_: RuntimeException) { CalendarDay(message = "Couldn't open your phone calendar.") }
    }
    val choicesFlow = remember(date, example) { store.choices(date, example) }
    val currentChoices by key(example, date) { choicesFlow.collectAsStateWithLifecycle(initialValue = null) }
    val choices = currentChoices ?: return
    fun choose(change: (RhythmChoices) -> RhythmChoices) = save { store.choose(date, example, change) }
    fun at(hour: Int, minute: Int = 0) = date.atTime(hour, minute).atZone(zone).toInstant().toEpochMilli()
    val time = if (example) at(9, 35) else now
    val briefTime = LocalTime.ofSecondOfDay((if (example) 450 else options.briefMinute.coerceIn(0, 1439)) * 60L)
    val scheduled = date.atTime(briefTime).atZone(zone).toInstant().toEpochMilli()
    LaunchedEffect(date, example, time, scheduled, choices.preparedAt) {
        if (time >= scheduled && (choices.preparedAt ?: 0L) < scheduled)
            save { store.choose(date, example) { current -> if ((current.preparedAt ?: 0L) < scheduled) current.copy(preparedAt = time) else current } }
    }
    val sampleEvent = AgendaEvent("example-workshop", "Harbor workshop", at(10), at(11))
    val events = if (example) listOf(sampleEvent) else phoneDay.events
    val sourceTasks = if (example) listOf(PhoneTask("example-print", "Print the Harbor workshop handouts due $date")) else if (options.tasks) tasks else emptyList()
    val covered = example || phoneDay.covered
    val day = remember(time, zone, events, sourceTasks, covered, choices) { planPhoneDay(time, zone, events, sourceTasks, covered, choices) }
    val commitment = day.commitment
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row {
            TextButton(onClick = { setExample(!example); stage = 1; editing = false }) { Text(if (example) "Leave fictional day" else "Try a fictional day") }
            if (!example) TextButton(onClick = { editing = !editing }) { Text(if (editing) "Close settings" else "Today settings") }
        }
        if (editing && !example) {
            RhythmOptions(options, onChange = { change -> save { store.update(change) } }, changeCalendar = { value ->
                if (value && !allowed) request.launch(permission) else save { store.update { it.copy(calendar = value) } }
            })
        }
        if (example) Text("Fictional day · $stage of 3", style = labelStyle)
        if (!example || stage == 1) {
            Text(if (example) "Morning brief · 9:35 AM" else "Morning brief", style = valueStyle)
            if (example || choices.preparedAt != null || time >= scheduled) {
                choices.preparedAt?.let { StillBody("Prepared at ${dayClock(it, zone)}") }
                if (!example) TextButton(onClick = {
                    val refreshed = System.currentTimeMillis()
                    revision++
                    choose { it.copy(preparedAt = refreshed) }
                }) { Text("Refresh brief") }
                if (commitment != null) StillBody((if (time >= commitment.start) "Now · " else "Up next · ") + commitment.title + " · " + dayClock(commitment.start, zone) + "–" + dayClock(commitment.end, zone))
                else if (covered) StillBody("No more timed commitments today.")
                else if (canRead) StillBody(phoneDay.message.ifEmpty { "Reading your calendar…" })
                if (!example && !canRead) {
                    TextButton(onClick = { if (allowed) save { store.update { it.copy(calendar = true) } } else request.launch(permission) }) { Text("Show my calendar") }
                    if (declined) StillBody("Allow calendar access in Android settings to see today’s events.")
                }
                if (example || options.tasks) {
                    if (day.due.isEmpty()) StillBody("No phone tasks due today or overdue.")
                    day.due.forEach { task -> StillBody((if (task.due == date) "Due today" else "Overdue · ${task.due}") + " · ${task.title}") }
                }
            } else {
                StillBody("Your brief is scheduled for ${briefTime.format(clockFormat)}.")
                TextButton(onClick = { choose { it.copy(preparedAt = System.currentTimeMillis()) } }) { Text("Prepare now") }
            }
        }
        if ((!example && options.tasks && options.suggest) || example && stage == 2) {
            Text(if (example) "Make a plan" else "Your day plan", style = valueStyle)
            choices.saved.forEach { block -> sourceTasks.firstOrNull { it.id == block.id && !it.done }?.let {
                StillBody("${dayClock(block.start, zone)}–${dayClock(block.end, zone)} · ${it.dayTask().title}")
                TextButton(onClick = { choose { choice -> choice.copy(saved = choice.saved.filterNot { it.id == block.id }) } }) { Text("Remove from plan") }
            } }
            choices.untimed.forEach { id -> sourceTasks.firstOrNull { it.id == id && !it.done }?.let { task ->
                StillBody("Any time · ${task.dayTask().title}")
                TextButton(onClick = { choose { it.copy(untimed = it.untimed - id) } }) { Text("Remove from plan") }
            } }
            val step = day.step
            if (step != null) {
                StillBody("Suggested · ${step.task.title}")
                StillBody("${dayClock(step.start, zone)}–${dayClock(step.end, zone)} · " + step.reason.replace("Your phone calendar", if (example) "The fictional calendar" else "Your phone calendar"))
                Row {
                    TextButton(onClick = { choose { it.add(step) } }) { Text("Add to day plan") }
                    TextButton(onClick = { choose { it.copy(dismissed = it.dismissed + step.task.id) } }) { Text("Dismiss") }
                }
            } else if (day.firstTask != null) {
                StillBody("Next task · ${day.firstTask.title}")
                StillBody(if (covered) "No 15-minute block fits before 5 PM." else "Show your phone calendar to find a 15-minute block.")
                Row {
                    TextButton(onClick = { choose { it.copy(untimed = it.untimed + day.firstTask.id) } }) { Text("Add without a time") }
                    TextButton(onClick = { choose { it.copy(dismissed = it.dismissed + day.firstTask.id) } }) { Text("Dismiss") }
                }
            } else if (choices.dismissed.isEmpty() && choices.saved.isEmpty() && choices.untimed.isEmpty()) {
                StillBody(if (sourceTasks.any { !it.done }) "No phone tasks due within the next seven days." else "Add a phone task to plan a 15-minute start.")
            }
            if (choices.dismissed.isNotEmpty()) TextButton(onClick = { choose { it.copy(dismissed = emptySet()) } }) { Text("Restore dismissed suggestions") }
        }
        if (commitment != null && ((!example && options.prep) || example && stage == 3)) {
            val hidden = commitment.id in choices.hiddenPrep
            var open by rememberSaveable(commitment.id, example) { mutableStateOf(false) }
            val expanded = !hidden && (example || open || commitment.start - time <= 30 * 60_000L)
            if (expanded) {
                Text("Meeting prep · ${commitment.title}", style = valueStyle)
                if (example) {
                    val sample = PhoneNote("fictional:harbor", "Harbor workshop.md", "# Harbor workshop\nWe agreed to print twelve handouts. Each table will mark a route on its map.\nWho will lead the first exercise?")
                    MeetingSource(meetingPassages(commitment.title, listOf(sample)).single(), fictional = true)
                } else MeetingNotes(commitment.title)
                TextButton(onClick = { open = false; choose { it.copy(hiddenPrep = it.hiddenPrep + commitment.id) } }) { Text("Dismiss prep") }
            } else TextButton(onClick = { open = true; choose { it.copy(hiddenPrep = it.hiddenPrep - commitment.id) } }) { Text("Open meeting prep") }
        }
        if (example) {
            Row {
                if (stage > 1) TextButton(onClick = { stage-- }) { Text("Back") }
                StillButton(when (stage) { 1 -> "Make a plan"; 2 -> "Open meeting prep"; else -> "Finish example" }, onClick = { if (stage < 3) stage++ else setExample(false) })
            }
        } else if (canRead && phoneDay.covered) {
            Text("Calendar", style = valueStyle)
            val upcoming = events.filter { it.end > now }.take(8)
            if (upcoming.isEmpty()) StillBody("No more events today.")
            upcoming.forEach { StillBody((if (it.allDay) "All day" else if (it.start <= now) "Now" else dayClock(it.start, zone)) + " · " + it.title) }
        }
    }
}

@Composable
private fun RhythmOptions(options: RhythmSettings, onChange: ((RhythmSettings) -> RhythmSettings) -> Unit, changeCalendar: (Boolean) -> Unit) {
    val context = LocalContext.current
    @Composable fun option(label: String, value: Boolean, changed: (Boolean) -> Unit) {
        Row(Modifier.fillMaxWidth().toggleable(value, role = Role.Checkbox, onValueChange = changed), verticalAlignment = Alignment.CenterVertically) {
            Checkbox(checked = value, onCheckedChange = null)
            Text(label)
        }
    }
    option("Use phone calendar", options.calendar && ContextCompat.checkSelfPermission(context, Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED, changeCalendar)
    option("Use phone tasks", options.tasks) { value -> onChange { it.copy(tasks = value) } }
    option("Suggest 15-minute blocks", options.suggest) { value -> onChange { it.copy(suggest = value) } }
    option("Prepare meetings from my chosen notes", options.prep) { value -> onChange { it.copy(prep = value) } }
    val time = LocalTime.ofSecondOfDay(options.briefMinute.coerceIn(0, 1439) * 60L)
    TextButton(onClick = {
        TimePickerDialog(context, { _, hour, minute -> onChange { it.copy(briefMinute = hour * 60 + minute) } }, time.hour, time.minute, android.text.format.DateFormat.is24HourFormat(context)).show()
    }) { Text("Morning brief time · ${time.format(clockFormat)}") }
}

@Composable
private fun MeetingNotes(title: String) {
    val context = LocalContext.current
    val sources = remember(context) { PhoneSources(context) }
    val vault = remember(context) { PhoneVault(context) }
    val notes by sources.notes.collectAsStateWithLifecycle(initialValue = emptyList())
    val tree by vault.folder.collectAsStateWithLifecycle(initialValue = null)
    var searchAll by rememberSaveable(title, tree) { mutableStateOf(false) }
    var passages by remember(title, notes, tree, searchAll) { mutableStateOf<List<MeetingExcerpt>?>(null) }
    var more by remember(title, tree, searchAll) { mutableStateOf(false) }
    var issue by remember(title, tree) { mutableStateOf("") }
    LaunchedEffect(title, notes, tree, searchAll) {
        issue = ""
        val selected = tree
        val matches = withContext(Dispatchers.Default) { meetingPassages(title, notes).toMutableList() }
        if (selected != null && meetingMatch(title, title) > 0) try {
            val listing = vault.list(selected)
            val files = listing.files.sortedByDescending { meetingMatch(title, it.title.substringAfterLast('/')) }
            val checked = if (searchAll) files else files.take(25)
            for (file in checked) {
                try {
                    val note = vault.read(file)
                    withContext(Dispatchers.Default) { matches += meetingPassages(title, listOf(note)) }
                } catch (e: CancellationException) { throw e } catch (_: Exception) { issue = "Some selected folder notes couldn't be read." }
                if (matches.distinctBy { it.note.source }.size >= 3) break
            }
            more = checked.size < files.size && matches.distinctBy { it.note.source }.size < 3
            if (!more && listing.limited && matches.isEmpty()) issue = "Searched the first 500 files or folders."
        } catch (e: CancellationException) { throw e } catch (_: Exception) { issue = "Couldn't open the selected notes folder." }
        passages = matches.distinctBy { it.note.source }.take(3)
    }
    if (issue.isNotEmpty()) StillBody(issue)
    val matches = passages
    if (matches == null) StillBody("Looking for related notes…")
    else if (matches.isEmpty()) StillBody(if (tree == null && notes.isEmpty()) "Choose a note or folder in Notes to prepare for this meeting." else "No closely matching passage in your chosen notes.")
    else matches.forEach { MeetingSource(it) }
    if (more) TextButton(onClick = { searchAll = true }) { Text("Search remaining folder notes") }
}

@Composable
private fun MeetingSource(excerpt: MeetingExcerpt, fictional: Boolean = false) {
    val (note, passage) = excerpt
    var open by remember(note) { mutableStateOf(false) }
    Text((if (fictional) "Fictional note · " else "") + "${passage.title} · line ${passage.line}", style = labelStyle)
    SelectionContainer { StillBody(passage.text.take(800)) }
    TextButton(onClick = { open = true }) { Text("Open source · " + note.title) }
    if (open) StillDialog(note.title, onDismiss = { open = false }, confirm = StillAction("Close", { open = false }), dismiss = null) {
        Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) {
            SelectionContainer { StillBody(note.body) }
        }
    }
}
