package org.myfastingapp.app.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import io.abbasi.daybook.ui.StillDialog
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.*

@Composable
internal fun SakinaSourcesScreen(notesPage: Boolean) {
    val context = LocalContext.current
    val store = remember(context) { PhoneSources(context) }
    val scope = rememberCoroutineScope()
    var kind by rememberSaveable { mutableStateOf(ImportKind.Markdown) }
    var pending by remember { mutableStateOf<ReviewedFile?>(null) }
    var reading by remember { mutableStateOf(false) }
    var problem by remember(notesPage) { mutableStateOf("") }
    val pick = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            reading = true
            problem = ""
            try {
                pending = store.review(uri, kind)
            } catch (e: CancellationException) { throw e }
            catch (e: Exception) { problem = e.localizedMessage ?: "Could not read this file." }
            finally { reading = false }
        }
    }
    fun choose(next: ImportKind) {
        kind = next
        // Markdown and CSV providers can both report application/octet-stream.
        pick.launch(arrayOf("*/*"))
    }

    val notes by store.notes.collectAsStateWithLifecycle(initialValue = emptyList())
    val transactions by store.transactions.collectAsStateWithLifecycle(initialValue = emptyList())
    val balances by store.balances.collectAsStateWithLifecycle(initialValue = emptyList())
    var draft by rememberSaveable { mutableStateOf("") }
    var query by rememberSaveable { mutableStateOf("") }
    var passages by remember { mutableStateOf(emptyList<Passage>()) }
    var readingNote by remember { mutableStateOf<PhoneNote?>(null) }
    LaunchedEffect(query, notes) {
        passages = if (query.isBlank()) emptyList() else withContext(Dispatchers.Default) { findPassages(notes, query) }
    }
    val enabled = !reading && pending == null
    LazyColumn(contentPadding = PaddingValues(horizontal = 22.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { ScreenTitle(if (notesPage) "Ask your notes" else "Finance") }
        if (notesPage) {
            item { StillTextField(draft, { draft = it }, "Question or phrase") }
            item { StillButton("Find passages", enabled = draft.isNotBlank(), onClick = { query = draft.trim() }) }
            if (query.isNotEmpty()) {
                item { StillBody(if (passages.isEmpty()) "No matching passage in your imported notes." else "Source passages matching “$query”") }
                items(passages) { passage ->
                    Column {
                        Text("${passage.title} · line ${passage.line}", style = labelStyle)
                        SelectionContainer { StillBody("“${passage.text.take(800)}”") }
                    }
                }
            }
            item { SakinaVaultSection(query) { readingNote = it } }
            item { ScreenTitle("On this phone") }
            item { StillButton("Choose Markdown note", enabled = enabled, kind = StillButtonKind.Secondary, onClick = { choose(ImportKind.Markdown) }) }
            items(notes, key = { it.source }) { note ->
                TextButton(onClick = { readingNote = note }) { Text(note.title) }
            }
        } else {
            item { StillButton("Choose transactions CSV", enabled = enabled, kind = StillButtonKind.Secondary, onClick = { choose(ImportKind.Transactions) }) }
            item { StillButton("Choose balances CSV", enabled = enabled, kind = StillButtonKind.Secondary, onClick = { choose(ImportKind.Balances) }) }
            item { Text("Spending", style = valueStyle) }
            if (transactions.isEmpty()) {
                item { StillBody("Import a USD statement with Date, Description and Amount. Include Type for transfers or refunds.") }
            } else {
                val months = transactions.groupBy { it.date.take(7) }.toSortedMap(reverseOrder())
                items(months.keys.toList()) { month ->
                    val rows = months.getValue(month)
                    StillBody(month + " · Spent " + usd(rows.sumOf { it.expense }) + " · Received " + usd(rows.sumOf { it.income }))
                }
            }
            item { AndroidPersonalPortfolio() }
            item { AndroidPortfolioAtlas() }
            item { Text("Net worth", style = valueStyle) }
            if (balances.isEmpty()) {
                item { StillBody("Import Date, Account and Balance. Use a negative balance or a Liability class for debt.") }
            } else {
                val accounts = latestBalances(balances)
                item { Text(usd(accounts.sumOf { it.amount }), style = MaterialTheme.typography.headlineMedium) }
                items(accounts, key = { it.account }) { row -> StillBody("${row.name} · ${usd(row.amount)} · ${row.date}") }
            }
        }
        if (reading) item { StillBody("Reading file…") }
        if (problem.isNotBlank()) item { StillBody(problem, ink = Palette.Danger) }
    }
    pending?.let { file ->
        StillDialog("Review import", onDismiss = { pending = null }, confirm = StillAction("Import", {
            if (!reading) scope.launch {
                reading = true
                try {
                    store.import(file)
                    pending = null
                } catch (e: CancellationException) { throw e }
                catch (e: Exception) { pending = null; problem = e.localizedMessage ?: "Could not save this import." }
                finally { reading = false }
            }
        })) {
            Text(file.name, style = valueStyle)
            when (file.kind) {
                ImportKind.Markdown -> {
                    StillBody("Save a private copy on this phone. Selecting the same document again updates its copy.")
                    StillBody(file.markdown.take(400))
                }
                else -> {
                    StillBody(if (file.kind == ImportKind.Transactions) "${file.rows.size} transactions. This replaces the phone's previous statement."
                        else "${file.rows.size} balances. This updates matching accounts and dates.")
                    file.rows.take(3).forEach { StillBody("${it.date} · ${it.name} · ${usd(it.amount)}") }
                }
            }
        }
    }
    readingNote?.let { note ->
        StillDialog(note.title, onDismiss = { readingNote = null }, confirm = StillAction("Close", { readingNote = null }), dismiss = null) {
            Column(Modifier.heightIn(max = 420.dp).verticalScroll(rememberScrollState())) { SelectionContainer { StillBody(note.body) } }
        }
    }
}
