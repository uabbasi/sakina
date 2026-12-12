package org.myfastingapp.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.*

@Composable
internal fun SakinaVaultSection(query: String, open: (PhoneNote) -> Unit) {
    val context = LocalContext.current
    val vault = remember(context) { PhoneVault(context) }
    val folder by vault.folder.collectAsStateWithLifecycle(null)
    val scope = rememberCoroutineScope()
    var issue by remember { mutableStateOf("") }
    var version by remember { mutableIntStateOf(0) }
    var listing by remember(folder) { mutableStateOf(VaultListing(emptyList(), false)) }
    var showing by remember(folder) { mutableIntStateOf(8) }
    var writing by remember { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    var found by remember(folder, query) { mutableStateOf(emptyList<Passage>()) }
    var missed by remember(folder, query) { mutableIntStateOf(0) }
    var scanning by remember { mutableStateOf(false) }
    fun perform(work: suspend () -> Unit) = scope.launch {
        try { work() } catch (e: CancellationException) { throw e }
        catch (_: Exception) { issue = "Couldn’t access the selected folder. Check the file or choose the folder again." }
    }
    val picker = rememberLauncherForActivityResult(OpenDocumentTree()) { uri ->
        if (uri != null) perform { vault.choose(uri); issue = ""; version++ }
    }
    LaunchedEffect(folder, version) {
        val tree = folder ?: return@LaunchedEffect
        try { listing = vault.list(tree); issue = "" } catch (e: CancellationException) { throw e }
        catch (_: Exception) { issue = "Couldn’t read the folder. Choose it again." }
    }
    LaunchedEffect(listing, query) {
        if (query.isBlank()) { scanning = false; return@LaunchedEffect }
        scanning = true
        try {
            var skipped = 0
            found = withContext(Dispatchers.IO) {
                val matches = mutableListOf<Passage>()
                for (file in listing.files) {
                    val note = try { vault.read(file) } catch (e: CancellationException) { throw e }
                    catch (_: Exception) { skipped++; continue }
                    matches.addAll(findPassages(listOf(note), query))
                    if (matches.size >= 5) break
                }
                matches.take(5)
            }
            missed = skipped
        } finally { scanning = false }
    }
    Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
        Text("Notes folder", style = valueStyle)
        if (folder == null) {
            StillBody("Choose an Obsidian vault or another Markdown folder to read its notes and create new ones there.")
            TextButton(onClick = { picker.launch(null) }) { Text("Choose folder") }
        } else {
            StillBody("${listing.files.size} Markdown notes" + if (listing.limited) " · first 500 files or folders" else "")
            Row {
                if (folder?.let(vault::canWrite) == true) TextButton(onClick = { writing = true }) { Text("Create note") }
                TextButton(onClick = { version++ }) { Text("Refresh") }
                TextButton(onClick = { perform { vault.choose(null) } }) { Text("Disconnect") }
            }
            if (query.isNotBlank()) {
                if (scanning) StillBody("Searching folder…")
                else if (found.isEmpty()) StillBody("No matching passage in the readable folder notes.")
                if (missed != 0) StillBody("$missed unavailable or oversized notes skipped.")
                for (passage in found) {
                    Text("${passage.title} · line ${passage.line}", style = labelStyle)
                    StillBody("“${passage.text.take(800)}”")
                }
            }
            listing.files.take(showing).forEach { file ->
                TextButton(onClick = { perform { open(vault.read(file)) } }) { Text(file.title) }
            }
            if (showing < listing.files.size) TextButton(onClick = { showing += 16 }) { Text("More notes") }
        }
        if (issue.isNotEmpty()) StillBody(issue, ink = Palette.Danger)
    }
    if (writing) {
        var title by remember { mutableStateOf("") }
        var body by remember { mutableStateOf("") }
        StillDialog("Create Markdown note", onDismiss = { if (!saving) writing = false }, confirm = StillAction("Save", {
            val tree = folder
            if (tree != null && title.isNotBlank() && body.isNotBlank() && !saving) perform {
                saving = true
                try { vault.create(tree, title, body); writing = false; version++ }
                finally { saving = false }
            }
        })) {
            StillTextField(title, { title = it }, "Title")
            OutlinedTextField(body, { body = it }, modifier = Modifier.fillMaxWidth(), label = { Text("Note") }, minLines = 3, maxLines = 7)
            if (issue.isNotBlank()) StillBody(issue, ink = Palette.Danger)
        }
    }
}
