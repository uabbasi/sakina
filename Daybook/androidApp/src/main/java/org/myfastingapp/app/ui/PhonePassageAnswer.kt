package org.myfastingapp.app.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.*
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.myfastingapp.app.data.*

@Composable
internal fun PhonePassageAnswer(question: String, passage: Passage) = key(question, passage) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var answer by remember { mutableStateOf("") }
    var running by remember { mutableStateOf(false) }
    TextButton(enabled = !running, onClick = {
        running = true
        scope.launch {
            try { answer = PhoneInference(context).answer(question, passage) }
            catch (e: CancellationException) { throw e }
            catch (_: Exception) { answer = "Local AI is unavailable. You can read the passage above." }
            finally { running = false }
        }
    }) { Text(if (running) "Reading on this phone…" else "Ask on this phone") }
    if (answer.isNotBlank()) SelectionContainer { StillBody(answer) }
}

@Composable
internal fun PhoneActivitySettings() {
    val context = LocalContext.current
    val inference = remember(context) { PhoneInference(context) }
    val entries by inference.activity.collectAsStateWithLifecycle(emptyList())
    val scope = rememberCoroutineScope()
    var opened by remember { mutableStateOf(false) }
    var confirmClear by remember { mutableStateOf(false) }
    TextButton(onClick = { opened = true }) { Text("AI activity · ${entries.size}") }
    if (opened) StillDialog("AI activity on this phone", onDismiss = { opened = false },
        confirm = StillAction("Done", { opened = false }), dismiss = null) {
        Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) {
            if (entries.isEmpty()) StillBody("When you ask the local model about a passage, its request and answer appear here.")
            for (entry in entries) {
                Text(entry.model + " · On this phone", style = valueStyle)
                StillBody(DateFormat.getDateTimeInstance().format(Date(entry.started)) + " · " + entry.outcome +
                    (entry.elapsedMs?.let { " · $it ms" } ?: ""))
                SelectionContainer { StillBody(entry.prompt) }
                entry.reply?.let { SelectionContainer { StillBody(it) } }
            }
            if (entries.isNotEmpty()) TextButton(onClick = { confirmClear = true }) { Text("Clear activity…") }
        }
    }
    if (confirmClear) StillDialog("Clear this phone’s AI activity?", onDismiss = { confirmClear = false },
        confirm = StillAction("Clear", { scope.launch { inference.clear(); confirmClear = false } })) {
        StillBody("This removes the saved questions, excerpts and answers from the activity history.")
    }
}
