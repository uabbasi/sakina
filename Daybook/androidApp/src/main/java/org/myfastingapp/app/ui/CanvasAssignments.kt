package org.myfastingapp.app.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.StillBody
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.*

@Composable
internal fun CanvasCoursePicker(feed: CalendarFeed, busy: Boolean, select: (Long?) -> Unit) {
    val courses = remember(feed.events) {
        feed.events.mapNotNull { it.canvas }.distinctBy { it.courseId }.sortedWith(compareBy({ it.courseName.lowercase() }, { it.courseId }))
    }
    if (courses.isEmpty()) {
        if (feed.events.isNotEmpty()) StillBody("Refresh Canvas to look for course details. Assignments without a verified course stay in this list.")
        return
    }
    val chosen = courses.find { it.courseId == feed.selectedCourse }
    var expanded by remember { mutableStateOf(false) }
    Box {
        TextButton(enabled = !busy, onClick = { expanded = true }) { Text("Course · " + (chosen?.courseName ?: "All assignments")) }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            DropdownMenuItem(text = { Text("All assignments") }, onClick = { expanded = false; select(null) })
            courses.forEach { course ->
                DropdownMenuItem(text = { Text(course.courseName) }, onClick = { expanded = false; select(course.courseId) })
            }
        }
    }
}

@Composable
internal fun CanvasStudyPlan(feed: CalendarFeed, now: Long) {
    val context = LocalContext.current
    val rhythm = remember(context) { PhoneRhythm(context) }
    val zone = ZoneId.systemDefault()
    val date = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    val settings by rhythm.settings.collectAsStateWithLifecycle(initialValue = null)
    val choices by key(date) { remember(date, rhythm) { rhythm.choices(date, false) }.collectAsStateWithLifecycle(initialValue = null) }
    if (settings?.suggest != true) return
    var resume by remember { mutableIntStateOf(0) }
    var allowed by remember { mutableStateOf(false) }
    LifecycleResumeEffect(context) {
        allowed = ContextCompat.checkSelfPermission(context, Manifest.permission.READ_CALENDAR) == PackageManager.PERMISSION_GRANTED
        resume++
        onPauseOrDispose { allowed = false }
    }
    val canRead = allowed && settings?.calendar == true
    var day by remember(date, zone, canRead, resume) { mutableStateOf(CalendarDay()) }
    LaunchedEffect(date, zone, canRead, resume, now / 60_000) {
        if (canRead) day = try { withContext(Dispatchers.IO) { readCalendar(context, date, zone) } }
            catch (e: CancellationException) { throw e }
            catch (_: RuntimeException) { CalendarDay() }
    }
    val covered = canRead && day.covered && choices != null
    val plan = canvasStudy(feed, now, zone, day.events, covered, choices?.saved.orEmpty()) ?: return
    val assignment = plan.assignment
    val source = assignment.canvas ?: return
    val due = eventDueText(assignment, zone)
    Column {
        Text("Study next", style = valueStyle)
        StillBody("Start “" + assignment.title + "” · due " + due)
        StillBody("Source · Canvas calendar, " + source.courseName)
        val slot = plan.slot
        if (slot != null) {
            val time = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withZone(zone)
            StillBody("Your phone calendar and day plan have 15 minutes open today, " +
                time.format(Instant.ofEpochMilli(slot.start)) + "–" + time.format(Instant.ofEpochMilli(slot.end)) + ".")
        } else if (plan.outsideWeek) StillBody("This assignment is more than a week away. Study times are suggested for assignments due in the next seven days.")
        else if (!covered) StillBody("No time suggested. Today needs access to a visible, synced phone calendar to check availability.")
        else StillBody("No 15-minute start fits today's planning hours before an assignment due in the next week.")
    }
}
