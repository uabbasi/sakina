package org.myfastingapp.app.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.abbasi.daybook.ui.*
import java.time.*
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import org.myfastingapp.app.data.*

@Composable
internal fun SakinaReadingScreen(page: String) {
    val context = LocalContext.current
    val feeds = remember(context) { PhoneFeeds(context) }
    val state by feeds.state.collectAsStateWithLifecycle(FeedState())
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    var message by remember(page) { mutableStateOf("") }
    var newQuotes by remember { mutableStateOf(emptyList<Quote>()) }
    var pendingModule by remember { mutableStateOf<ReadingModule?>(null) }
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    var address by remember { mutableStateOf("") }
    fun runAction(failure: String, action: suspend () -> Unit) {
        if (busy) return
        busy = true
        message = ""
        scope.launch {
            try { action() } catch (e: CancellationException) { throw e }
            catch (_: Exception) { message = failure }
            finally { busy = false }
        }
    }
    fun open(url: String) {
        try { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE)) }
        catch (_: ActivityNotFoundException) { message = "Install a browser to open the source." }
    }
    val modulePicker = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) runAction("Choose a Sakina quote module, up to 128 KB.") {
            pendingModule = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                requireNotNull(context.contentResolver.openInputStream(uri)).use {
                    readQuoteModule(it.readNBytes(128 * 1024 + 1))
                }
            }
        }
    }
    val pick = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) runAction("Choose a UTF-8 Markdown quote collection up to 256 KB.") {
            val note = PhoneSources(context).review(uri, ImportKind.Markdown)
            newQuotes = markdownQuotes(note.name, note.markdown)
            if (newQuotes.isEmpty()) message = "Begin each quote with > and leave a blank line between quotes."
        }
    }
    val catalog = remember(context) {
        context.assets.open("preset-readings.json").use { readQuoteModule(it.readBytes(), builtIn = true) }
    }
    val presets = state.readingModule ?: catalog
    val today by produceState(LocalDate.now()) {
        while (true) {
            value = LocalDate.now()
            kotlinx.coroutines.delay(60_000)
        }
    }
    val feedTime by produceState(System.currentTimeMillis(), page) {
        while (page == "Feeds") {
            value = System.currentTimeMillis()
            kotlinx.coroutines.delay(60_000L - value % 60_000L)
        }
    }
    LazyColumn(contentPadding = PaddingValues(22.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { ScreenTitle(page) }
        when (page) {
            "Quotes" -> {
                val quotes = when {
                    state.quotes.isEmpty() -> presets.quotes
                    state.mixQuotes -> presets.quotes + state.quotes
                    else -> state.quotes
                }
                val quote = quotes[Math.floorMod(today.toEpochDay() + 719_163, quotes.size.toLong()).toInt()]
                item { DailyReading(quote, landscape = !presets.readingPage) }
                quote.link?.let { url -> item { TextButton(onClick = { open(url) }) { Text("Read source") } } }
                item { StillButton("Choose quote collection", enabled = !busy, kind = StillButtonKind.Secondary,
                    onClick = { pick.launch(arrayOf("*/*")) }) }
                item { StillBody("Readings · " + presets.name) }
                item { TextButton(onClick = { modulePicker.launch(arrayOf("*/*")) }) { Text("Choose a quote module…") } }
                if (state.readingModule != null) item { TextButton(onClick = {
                    runAction("Couldn't change readings.") { feeds.setModule(null) }
                }) { Text("Restore Sakina’s 50 readings") } }
                if (state.quotes.isNotEmpty()) item {
                    TextButton(onClick = { runAction("Couldn't change readings.") { feeds.mixQuotes(!state.mixQuotes) } }) {
                        Text(if (state.mixQuotes) "Use only my collection" else "Mix my collection with these readings")
                    }
                }
                if (state.quotes.isNotEmpty()) item { TextButton(onClick = { runAction("Couldn't change the quote collection.") { feeds.setQuotes(emptyList()) } }) { Text("Use included quotes") } }
            }
            "News" -> {
                item { StillBody("Select publications, then refresh to read their latest headlines. Your last download is available offline.") }
                newsSources.keys.forEach { name ->
                    item {
                        val selected = name in state.sources
                        Row(Modifier.fillMaxWidth().heightIn(min = 44.dp).toggleable(selected, enabled = !busy, role = Role.Checkbox) {
                            runAction("Couldn't change subscriptions.") { feeds.subscribe(name, it) }
                        }, verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(checked = selected, onCheckedChange = null); Text(name, Modifier.padding(start = 10.dp))
                        }
                    }
                }
                item { StillButton("Refresh selected sources", enabled = !busy && state.sources.isNotEmpty(), onClick = {
                    runAction("Couldn't read the selected publications.") {
                        val failed = mutableListOf<String>()
                        for (source in state.sources) try { feeds.refreshNews(source) }
                        catch (e: CancellationException) { throw e }
                        catch (_: Exception) { failed.add(source) }
                        if (failed.isNotEmpty()) message = "Couldn’t refresh " + failed.joinToString(", ") + "."
                    }
                }) }
                state.sources.forEach { name ->
                    state.news[name]?.let { bulletin ->
                        item { Text(name, style = valueStyle); StillBody("Updated " + readTime(bulletin.readAt)) }
                        bulletin.items.forEach { story -> item { TextButton(onClick = { open(story.url) }) { Text(story.title) } } }
                    }
                }
            }
            "Feeds" -> {
                item { StillBody("Connect a Trello board or a personal calendar feed to see upcoming cards and Canvas assignments.") }
                for (kind in listOf("Trello", "Canvas")) {
                    val feed = state.calendars[kind]
                    item { Text(kind, style = valueStyle) }
                    if (feed == null) item { StillButton("Connect $kind", onClick = { editing = kind; address = "" }, kind = StillButtonKind.Secondary, enabled = !busy) }
                    else {
                        item {
                            if (kind == "Trello" && trelloBoardAddress(feed.url) != null) StillBody("Public Trello board")
                            StillBody("Updated " + readTime(feed.readAt))
                        }
                        if (kind == "Canvas") {
                            val rows = feed.upcomingCanvas(feedTime, ZoneId.systemDefault())
                            item { CanvasCoursePicker(feed, busy) { course ->
                                runAction("Couldn't change the selected course.") { feeds.selectCanvasCourse(feed.url, course) }
                            } }
                            if (feed.selectedCourse != null && rows.isNotEmpty()) item { CanvasStudyPlan(feed, feedTime) }
                            if (rows.isEmpty()) item { StillBody("No upcoming assignments in this feed for the current selection.") }
                            rows.take(200).forEach { event -> item {
                                val source = event.canvas
                                val url = source?.assignmentUrl(feed.url)
                                val label = eventText(event) + if (feed.selectedCourse == null && source != null) " · " + source.courseName else ""
                                if (url == null) StillBody(label)
                                else TextButton(onClick = { open(url) }) { Text(label) }
                            } }
                            if (rows.size > 200) item { StillBody("Showing the next 200 assignments.") }
                        } else {
                            val upcoming = upcoming(feed.events, feedTime)
                            if (upcoming.isEmpty()) item { StillBody("No upcoming dated items.") }
                            upcoming.take(25).forEach { event -> item { StillBody(eventText(event)) } }
                        }
                        item { Row {
                            TextButton(enabled = !busy, onClick = { runAction("Couldn't refresh the $kind calendar. Your previous download is available.") {
                                try { feeds.connect(kind, feed.url, feed.url) }
                                catch (e: TrelloBoardProblem) { message = e.message.orEmpty() + " Showing the previous download." }
                            } }) { Text("Refresh") }
                            TextButton(enabled = !busy, onClick = { runAction("Couldn't disconnect $kind.") { feeds.forget(kind) } }) { Text("Disconnect") }
                        } }
                    }
                }
            }
        }
        if (busy) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
        if (message.isNotBlank()) item { StillBody(message, ink = Palette.Danger) }
    }
    pendingModule?.let { module ->
        StillDialog("Use “" + module.name + "” for readings?", onDismiss = { pendingModule = null },
            confirm = StillAction("Use module", { runAction("Couldn't save readings.") { feeds.setModule(module); pendingModule = null } })) {
            StillBody("${module.quotes.size} quotes · " + module.quotes.first().text.take(160))
        }
    }
    if (newQuotes.isNotEmpty()) {
        StillDialog("Use this quote collection?", onDismiss = { newQuotes = emptyList() }, confirm = StillAction("Use collection", {
            runAction("Couldn't save the collection.") { feeds.setQuotes(newQuotes); newQuotes = emptyList() }
        })) { StillBody("${newQuotes.size} quotes · " + newQuotes.first().credit); StillBody(newQuotes.first().text.take(400)) }
    }
    editing?.let { kind ->
        val board = if (kind == "Trello") trelloBoardAddress(address) else null
        StillDialog("Connect $kind", onDismiss = { editing = null; address = "" }, confirm = StillAction(if (board == null) "Connect" else "Check public board", {
            val url = board ?: calendarAddress(kind, address)
            editing = null
            address = ""
            if (url == null) message = if (kind == "Trello") "Paste a Trello board link or its personal calendar link." else "Paste the private calendar feed link from $kind."
            else runAction("Couldn't read the $kind calendar. Check the link and your connection.") {
                try { feeds.connect(kind, url, null) } catch (e: TrelloBoardProblem) { message = e.message.orEmpty() }
            }
        })) {
            StillBody(if (kind == "Trello") "Paste a board link to check its public visibility. For a private board, open Calendar in Trello, choose Sync to personal calendar and copy the feed link."
                else "In Canvas Calendar, open Calendar Feed and copy its private address.")
            StillTextField(address, { address = it }, if (kind == "Trello") "Board or personal calendar link" else "Private calendar feed", keyboardType = KeyboardType.Uri)
            if (board != null) StillBody("Check public board sends the board ID to Trello. If it is public, Sakina reads its dated cards.")
        }
    }
}

private fun readTime(millis: Long) = Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT))
private fun upcoming(events: List<FeedEvent>, now: Long): List<FeedEvent> {
    val start = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).toLocalDate().atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
    return events.filter { it.at >= if (it.allDay) start else now }
}
internal fun eventDueText(event: FeedEvent, zone: ZoneId = ZoneId.systemDefault()): String =
    if (event.allDay) event.dueDate(zone).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM))
    else Instant.ofEpochMilli(event.at).atZone(zone).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT))

private fun eventText(event: FeedEvent) = eventDueText(event) + " · " + event.title

@Composable
internal fun SakinaFeedAgenda(now: Long) {
    val context = LocalContext.current
    val store = remember(context) { PhoneFeeds(context) }
    val state by store.state.collectAsStateWithLifecycle(FeedState())
    state.calendars.forEach { (kind, feed) ->
        val rows = if (kind == "Canvas") feed.upcomingCanvas(now, ZoneId.systemDefault()) else upcoming(feed.events, now)
        rows.firstOrNull()?.let { StillBody(kind + " · " + eventText(it)) }
    }
}

@Composable
private fun DailyReading(quote: Quote, landscape: Boolean) {
    if (!landscape) {
        Text("“${quote.text}”", style = MaterialTheme.typography.headlineSmall)
        StillBody(quote.credit)
        return
    }
    androidx.compose.material3.Surface(shape = androidx.compose.foundation.shape.RoundedCornerShape(18.dp)) {
        Box(Modifier.fillMaxWidth().heightIn(min = 205.dp)) {
            androidx.compose.foundation.Image(
                painter = androidx.compose.ui.res.painterResource(when (quote.landscape) {
                    "Tideland" -> org.myfastingapp.app.R.drawable.sakina_tideland
                    "Moonlake" -> org.myfastingapp.app.R.drawable.sakina_moonlake
                    else -> org.myfastingapp.app.R.drawable.sakina_meadow
                }),
                contentDescription = null, contentScale = androidx.compose.ui.layout.ContentScale.Crop,
                modifier = Modifier.matchParentSize()
            )
            Box(Modifier.matchParentSize().background(androidx.compose.ui.graphics.Color.Black.copy(alpha = .66f)))
            Column(Modifier.align(androidx.compose.ui.Alignment.CenterStart).padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text("“${quote.text}”", color = androidx.compose.ui.graphics.Color.White,
                    style = MaterialTheme.typography.headlineSmall, fontFamily = androidx.compose.ui.text.font.FontFamily.Serif)
                Text(quote.credit, color = androidx.compose.ui.graphics.Color.White, style = MaterialTheme.typography.labelLarge)
            }
        }
    }
}
