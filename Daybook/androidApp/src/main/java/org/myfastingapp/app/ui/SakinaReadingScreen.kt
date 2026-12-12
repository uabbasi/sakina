package org.myfastingapp.app.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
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
    val pick = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) runAction("Choose a UTF-8 Markdown quote collection up to 256 KB.") {
            val note = PhoneSources(context).review(uri, ImportKind.Markdown)
            newQuotes = markdownQuotes(note.name, note.markdown)
            if (newQuotes.isEmpty()) message = "Begin each quote with > and leave a blank line between quotes."
        }
    }
    LazyColumn(contentPadding = PaddingValues(22.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item { ScreenTitle(page) }
        when (page) {
            "Quotes" -> {
                val quotes = state.quotes.ifEmpty { includedQuotes }
                val quote = quotes[Math.floorMod(LocalDate.now().toEpochDay(), quotes.size.toLong()).toInt()]
                item { Text("“${quote.text}”", style = MaterialTheme.typography.headlineSmall); StillBody(quote.credit) }
                quote.link?.let { url -> item { TextButton(onClick = { open(url) }) { Text("Read source") } } }
                item { StillButton("Choose quote collection", enabled = !busy, kind = StillButtonKind.Secondary,
                    onClick = { pick.launch(arrayOf("*/*")) }) }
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
                item { StillBody("Connect a private calendar link to read upcoming Trello cards or Canvas assignments on this phone.") }
                for (kind in listOf("Trello", "Canvas")) {
                    val feed = state.calendars[kind]
                    item { Text(kind, style = valueStyle) }
                    if (feed == null) item { StillButton("Connect $kind", onClick = { editing = kind; address = "" }, kind = StillButtonKind.Secondary, enabled = !busy) }
                    else {
                        item { StillBody("Updated " + readTime(feed.readAt)) }
                        val upcoming = upcoming(feed.events, System.currentTimeMillis())
                        if (upcoming.isEmpty()) item { StillBody("No upcoming dated items.") }
                        upcoming.take(25).forEach { event -> item { StillBody(eventText(event)) } }
                        item { Row {
                            TextButton(enabled = !busy, onClick = { runAction("Couldn't refresh the $kind calendar. Your previous download is available.") { feeds.connect(kind, feed.url, feed.url) } }) { Text("Refresh") }
                            TextButton(enabled = !busy, onClick = { runAction("Couldn't disconnect $kind.") { feeds.forget(kind) } }) { Text("Disconnect") }
                        } }
                    }
                }
            }
        }
        if (busy) item { LinearProgressIndicator(Modifier.fillMaxWidth()) }
        if (message.isNotBlank()) item { StillBody(message, ink = Palette.Danger) }
    }
    if (newQuotes.isNotEmpty()) {
        StillDialog("Use this quote collection?", onDismiss = { newQuotes = emptyList() }, confirm = StillAction("Use collection", {
            runAction("Couldn't save the collection.") { feeds.setQuotes(newQuotes); newQuotes = emptyList() }
        })) { StillBody("${newQuotes.size} quotes · " + newQuotes.first().credit); StillBody(newQuotes.first().text.take(400)) }
    }
    editing?.let { kind ->
        StillDialog("Connect $kind", onDismiss = { editing = null; address = "" }, confirm = StillAction("Connect", {
            val url = calendarAddress(kind, address)
            editing = null
            address = ""
            if (url == null) message = "Paste the private calendar feed link from $kind."
            else runAction("Couldn't read the $kind calendar. Check the private feed link and your connection.") { feeds.connect(kind, url, null) }
        })) {
            StillBody(if (kind == "Trello") "In your board’s calendar, copy the personal iCalendar feed link." else "In Canvas Calendar, open Calendar Feed and copy its private address.")
            StillTextField(address, { address = it }, "Private calendar feed", keyboardType = KeyboardType.Uri)
        }
    }
}

private fun readTime(millis: Long) = Instant.ofEpochMilli(millis).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofLocalizedDateTime(FormatStyle.SHORT))
private fun upcoming(events: List<FeedEvent>, now: Long): List<FeedEvent> {
    val start = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).toLocalDate().atStartOfDay(ZoneId.systemDefault()).toInstant().toEpochMilli()
    return events.filter { it.at >= if (it.allDay) start else now }
}
private fun eventText(event: FeedEvent): String {
    val date = Instant.ofEpochMilli(event.at).atZone(ZoneId.systemDefault())
    val whenText = if (event.allDay) date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)) else readTime(event.at)
    return "$whenText · ${event.title}"
}

@Composable
internal fun SakinaFeedAgenda(now: Long) {
    val context = LocalContext.current
    val store = remember(context) { PhoneFeeds(context) }
    val state by store.state.collectAsStateWithLifecycle(FeedState())
    state.calendars.forEach { (kind, feed) ->
        upcoming(feed.events, now).firstOrNull()?.let { StillBody(kind + " · " + eventText(it)) }
    }
}
