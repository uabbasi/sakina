package org.myfastingapp.app.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Checkbox
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.Tab
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import io.abbasi.daybook.ui.StillDialog
import java.io.IOException
import java.time.Instant
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.myfastingapp.app.data.SakinaPlanner
import org.myfastingapp.app.data.privateMacOrigin

@Composable
internal fun SakinaScreen(daybook: MyFastingAppUiState, showMessage: (String) -> Unit) {
    var page by rememberSaveable { mutableStateOf("Today") }
    Column {
        val pages = listOf("Today", "Notes", "Finance", "Quotes", "News", "Feeds")
        PrimaryScrollableTabRow(selectedTabIndex = pages.indexOf(page), edgePadding = 0.dp) {
            pages.forEach { label -> Tab(selected = page == label, onClick = { page = label }, text = { Text(label) }) }
        }
        when (page) {
            "Today" -> SakinaToday(daybook, showMessage)
            "Notes", "Finance" -> SakinaSourcesScreen(notesPage = page == "Notes")
            else -> SakinaReadingScreen(page)
        }
    }
}

@Composable
private fun SakinaToday(daybook: MyFastingAppUiState, showMessage: (String) -> Unit) {
    val context = LocalContext.current
    val store = remember(context) { SakinaPlanner(context) }
    val state by store.state.collectAsStateWithLifecycle(initialValue = null)
    val planner = state ?: return
    val scope = rememberCoroutineScope()
    var draft by rememberSaveable { mutableStateOf("") }
    var showMacSetup by rememberSaveable { mutableStateOf(false) }
    var writing by remember { mutableStateOf(false) }
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) {
        while (true) {
            now = System.currentTimeMillis()
            delay(60_000 - now % 60_000)
        }
    }
    val localTime = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault())
    var example by rememberSaveable { mutableStateOf(false) }
    fun save(change: suspend () -> Unit) {
        scope.launch {
            try {
                change()
            } catch (_: IOException) {
                showMessage("Your change couldn't be saved on this phone. Try again.")
            }
        }
    }
    LazyColumn(
        modifier = Modifier.testTag("sakina-today-list"),
        contentPadding = PaddingValues(horizontal = 22.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            if (!example) Text(localTime.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL)), style = labelStyle)
            ScreenTitle(if (example) "A fictional morning" else "Daily brief")
        }
        item("daily-rhythm") { SakinaAgenda(localTime.toLocalDate(), now, planner.tasks, example, { example = it }, showMessage) }
        if (example) return@LazyColumn
        item {
            StillBody(fastBrief(daybook, now, localTime.zone))
            HorizontalDivider(Modifier.padding(top = 14.dp), color = Palette.Rule)
        }
        item { SakinaFeedAgenda(now) }
        item {
            ScreenTitle("Phone tasks")
            StillTextField(draft, { if (it.isBlank() || org.myfastingapp.app.data.validTaskTitle(it)) draft = it }, label = "New task")
            StillBody("For a deadline, include “due YYYY-MM-DD” in the task.")
        }
        item {
            StillButton("Add task", enabled = draft.isNotBlank() && !writing, onClick = {
                val title = draft
                writing = true
                save {
                    try {
                        store.add(title)
                        if (draft == title) draft = ""
                    } finally {
                        writing = false
                    }
                }
            })
        }
        items(planner.tasks.sortedBy { it.done }, key = { it.id }) { task ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp)
                    .toggleable(value = task.done, role = Role.Checkbox) { done -> save { store.complete(task.id, done) } },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Checkbox(checked = task.done, onCheckedChange = null)
                Text(task.title, Modifier.padding(start = 12.dp),
                    textDecoration = if (task.done) TextDecoration.LineThrough else TextDecoration.None)
            }
        }
        item { SakinaTaskTransfer(planner.tasks, store, showMessage) }
        item {
            HorizontalDivider(Modifier.padding(top = 8.dp), color = Palette.Rule)
            ScreenTitle("Mac workspace")
            StillBody("Phone tasks stay here. Pair with your Mac to see its day plan and update tasks in your vault.")
        }
        item {
            val origin = planner.macOrigin
            if (origin == null) {
                StillButton("Connect to Mac", onClick = { showMacSetup = true }, kind = StillButtonKind.Secondary)
            } else {
                StillButton("Open Mac workspace", onClick = {
                    try {
                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(origin)).addCategory(Intent.CATEGORY_BROWSABLE))
                    } catch (_: ActivityNotFoundException) {
                        showMessage("Install a browser to open your Mac workspace.")
                    }
                })
                TextButton(onClick = { showMacSetup = true }) { Text("Connection settings") }
            }
        }
    }

    if (showMacSetup) {
        var address by rememberSaveable { mutableStateOf(planner.macOrigin.orEmpty()) }
        var invalid by rememberSaveable { mutableStateOf(false) }
        StillDialog("Connect to your Mac", onDismiss = { showMacSetup = false }, confirm = StillAction("Save", {
            val origin = privateMacOrigin(address)
            if (origin == null) invalid = true
            else save {
                store.setMacOrigin(origin)
                showMacSetup = false
            }
        })) {
            StillBody("Open Phone in Sakina on your Mac. Connect both devices to Tailscale and paste the private address shown there. The browser will ask for the pairing code.")
            StillTextField(address, { address = it; invalid = false }, "Private HTTPS address", keyboardType = KeyboardType.Uri)
            if (invalid) StillBody("Enter the HTTPS ts.net address from your Mac, including its port.", ink = Palette.Danger)
            if (planner.macOrigin != null) {
                TextButton(onClick = { save { store.setMacOrigin(null); showMacSetup = false } }) { Text("Forget address") }
            }
        }
    }
}

internal fun fastBrief(state: MyFastingAppUiState, now: Long, zone: ZoneId): String {
    val today = Instant.ofEpochMilli(now).atZone(zone).toLocalDate()
    val clock = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT)
    state.activeSession?.let { session ->
        val target = Instant.ofEpochMilli(session.startEpochMillis + session.displayTargetSeconds() * 1_000).atZone(zone)
        val date = if (target.toLocalDate() == today) "" else target.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.SHORT)) + " at "
        return "Daybook · Fast target · " + date + target.format(clock) + "."
    }
    val schedule = state.settings.schedule
    if (schedule.isSet && today.dayOfWeek in schedule.days && state.settings.skipStartNudgesOn != today) {
        val time = LocalTime.ofSecondOfDay(schedule.startMinuteOfDay * 60L)
        return "Daybook · Today's fast is scheduled for " + time.format(clock) + "."
    }
    return "Daybook · No fast running or scheduled today."
}
