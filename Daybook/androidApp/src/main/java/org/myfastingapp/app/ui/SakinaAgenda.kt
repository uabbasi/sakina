package org.myfastingapp.app.ui

import android.Manifest
import android.content.ContentUris
import android.content.pm.PackageManager
import android.provider.CalendarContract.Instances
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import io.abbasi.daybook.ui.StillBody
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
internal fun SakinaAgenda(date: LocalDate, now: Long) {
    val context = LocalContext.current
    val permission = Manifest.permission.READ_CALENDAR
    var allowed by remember { mutableStateOf(false) }
    var resumed by remember { mutableIntStateOf(0) }
    var declined by rememberSaveable { mutableStateOf(false) }
    var lines by remember { mutableStateOf(emptyList<String>()) }
    var status by remember { mutableStateOf("") }
    val request = rememberLauncherForActivityResult(RequestPermission()) { granted -> allowed = granted; declined = !granted }
    LifecycleResumeEffect(Unit) {
        allowed = ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
        resumed++
        onPauseOrDispose { }
    }
    LaunchedEffect(allowed, date, resumed, now / 60_000) {
        if (!allowed) return@LaunchedEffect
        val zone = ZoneId.systemDefault()
        // All-day events are midnight UTC. Include UTC bounds and filter them by their calendar dates.
        val from = minOf(date.atStartOfDay(zone).toInstant(), date.atStartOfDay(ZoneId.of("UTC")).toInstant())
        val until = maxOf(date.plusDays(1).atStartOfDay(zone).toInstant(), date.plusDays(1).atStartOfDay(ZoneId.of("UTC")).toInstant())
        val builder = Instances.CONTENT_URI.buildUpon()
        ContentUris.appendId(builder, from.toEpochMilli())
        ContentUris.appendId(builder, until.toEpochMilli())
        try {
            lines = withContext(Dispatchers.IO) {
                val columns = arrayOf(Instances.TITLE, Instances.BEGIN, Instances.END, Instances.ALL_DAY)
                context.contentResolver.query(builder.build(), columns, "${Instances.VISIBLE}=1", null, "${Instances.BEGIN} ASC")?.use { rows ->
                    buildList {
                        while (rows.moveToNext() && size < 8) {
                            val start = Instant.ofEpochMilli(rows.getLong(1))
                            val end = Instant.ofEpochMilli(rows.getLong(2))
                            val allDay = rows.getInt(3) != 0
                            val eventZone = if (allDay) ZoneId.of("UTC") else zone
                            if (start.atZone(eventZone).toLocalDate() > date || end <= date.atStartOfDay(eventZone).toInstant()) continue
                            if (!allDay && end.toEpochMilli() <= now) continue
                            val time = when {
                                allDay -> "All day"
                                start.toEpochMilli() < now -> "Now"
                                else -> start.atZone(zone).format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT))
                            }
                            add(time + " · " + (rows.getString(0) ?: "Untitled event"))
                        }
                    }
                } ?: throw IllegalStateException()
            }
            status = if (lines.isEmpty()) "No more events today." else ""
        } catch (_: SecurityException) {
            allowed = false
        } catch (_: IllegalStateException) {
            lines = emptyList()
            status = "Couldn't open your phone calendar."
        }
    }
    Text("Calendar", style = valueStyle)
    if (allowed) {
        if (status.isNotEmpty()) StillBody(status)
        lines.forEach { StillBody(it) }
    } else {
        TextButton(onClick = { request.launch(permission) }) { Text("Show my calendar") }
        if (declined) StillBody("Allow calendar access in Android settings to see today’s events.")
    }
}
