package org.myfastingapp.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.CreateDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.foundation.layout.Row
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import io.abbasi.daybook.ui.*
import java.nio.ByteBuffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.*

@Composable
internal fun SakinaTaskTransfer(tasks: List<PhoneTask>, store: SakinaPlanner, showMessage: (String) -> Unit) {
    val resolver = LocalContext.current.contentResolver
    val scope = rememberCoroutineScope()
    var review by remember { mutableStateOf<List<PhoneTask>?>(null) }
    fun run(action: suspend () -> Unit) {
        scope.launch {
            try { withContext(Dispatchers.IO) { action() } }
            catch (e: CancellationException) { throw e }
            catch (_: Exception) { showMessage("Couldn't transfer tasks. Choose a readable Sakina Tasks.md file or a writable destination.") }
        }
    }
    val write = rememberLauncherForActivityResult(CreateDocument("text/markdown")) { uri ->
        if (uri != null) run {
            checkNotNull(resolver.openOutputStream(uri, "wt")).use { it.write(tasksMarkdown(tasks).toByteArray()) }
            withContext(Dispatchers.Main) { showMessage("Phone tasks exported.") }
        }
    }
    val read = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) run {
            val bytes = checkNotNull(resolver.openInputStream(uri)).use { it.readNBytes(4_194_305) }
            require(bytes.size <= 4_194_304)
            val found = tasksFromMarkdown(Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString())
            withContext(Dispatchers.Main) {
                if (found.isEmpty()) showMessage("No Sakina task IDs were found in this Markdown file.")
                else review = found
            }
        }
    }
    Row {
        TextButton(onClick = { write.launch("Sakina Tasks.md") }) { Text("Export tasks") }
        TextButton(onClick = { read.launch(arrayOf("*/*")) }) { Text("Import tasks") }
    }
    review?.let { rows ->
        StillDialog("Import phone tasks?", onDismiss = { review = null }, confirm = StillAction("Import", {
            run { store.merge(rows); withContext(Dispatchers.Main) { review = null; showMessage("Tasks imported.") } }
        })) {
            StillBody("${rows.size} tasks. Matching IDs update their title and completion. Other phone tasks stay in your list.")
            rows.take(3).forEach { StillBody((if (it.done) "Completed · " else "Open · ") + it.title) }
        }
    }
}
