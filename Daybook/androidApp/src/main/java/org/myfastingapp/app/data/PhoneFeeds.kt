package org.myfastingapp.app.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import java.io.StringReader
import java.net.URI
import java.time.*
import java.time.format.DateTimeFormatter
import java.time.format.ResolverStyle
import javax.net.ssl.HttpsURLConnection
import javax.xml.parsers.DocumentBuilderFactory
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.w3c.dom.Element
import org.xml.sax.InputSource

internal val newsSources = linkedMapOf(
    "BBC News" to "https://feeds.bbci.co.uk/news/world/rss.xml",
    "Le Monde in English" to "https://www.lemonde.fr/en/international/rss_full.xml",
    "Ars Technica" to "https://feeds.arstechnica.com/arstechnica/index/",
    "Hacker News" to "https://news.ycombinator.com/rss",
    "Techmeme" to "https://www.techmeme.com/feed.xml",
    "NASA News" to "https://www.nasa.gov/news-release/feed/",
    "ScienceDaily" to "https://www.sciencedaily.com/rss/earth_climate.xml",
    "The Hechinger Report" to "https://hechingerreport.org/feed/",
    "U.S. Bureau of Labor Statistics" to "https://www.bls.gov/feed/bls_latest.rss",
)

@Serializable internal data class Quote(val text: String, val credit: String, val link: String? = null, val landscape: String? = null)
@Serializable internal data class ReadingPreset(val text: String, val attribution: String? = null, val work: String? = null,
    val source: String? = null, val landscape: String? = null)
@Serializable private data class ReadingManifest(val version: Int, val id: String, val name: String,
    val presets: List<ReadingPreset>, val presentation: String = "landscape")
@Serializable internal data class ReadingModule(val name: String, val quotes: List<Quote>, val readingPage: Boolean = false)

internal fun readQuoteModule(data: ByteArray, builtIn: Boolean = false): ReadingModule {
    require(data.size <= 128 * 1024)
    val manifest = Json.decodeFromString<ReadingManifest>(data.decodeToString(throwOnInvalidSequence = true))
    require(manifest.version == 1 && manifest.id.length <= 80 && manifest.name.isNotBlank() && manifest.name.length <= 52)
    require(Regex("[a-z][a-z0-9-]*(\\.[a-z][a-z0-9-]*)+").matches(manifest.id))
    require(if (builtIn) manifest.id == "sakina.quotes" else !manifest.id.startsWith("sakina."))
    require(manifest.presets.size in 1..160 && manifest.presentation in setOf("landscape", "readingPage"))
    return ReadingModule(manifest.name, manifest.presets.map { preset ->
        require(preset.text.isNotBlank() && preset.text.length <= 800 &&
            listOfNotNull(preset.attribution, preset.work).all { it.isNotBlank() && it.length <= 160 })
        if (preset.source != null) {
            val uri = URI(preset.source)
            require(preset.source.length <= 2048 && uri.scheme == "https" && !uri.host.isNullOrBlank() && uri.userInfo == null)
        }
        val credit = listOfNotNull(preset.attribution, preset.work).joinToString(" · ").ifEmpty { manifest.name }
        require(preset.landscape == null || preset.landscape in setOf("DawnMeadow", "Tideland", "Moonlake"))
        Quote(preset.text, credit, preset.source, preset.landscape)
    }, readingPage = manifest.presentation == "readingPage")
}

internal fun markdownQuotes(name: String, markdown: String): List<Quote> {
    val result = mutableListOf<Quote>()
    val lines = mutableListOf<String>()
    var start = 0
    fun finish() {
        if (lines.isNotEmpty()) result.add(Quote(lines.joinToString("\n"), "$name · line $start"))
        lines.clear()
    }
    markdown.lineSequence().forEachIndexed { i, line ->
        if (line.trimStart().startsWith('>')) {
            if (lines.isEmpty()) start = i + 1
            lines.add(line.trimStart().drop(1).trim())
        } else finish()
    }
    finish()
    return result.filter { it.text.isNotBlank() }
}

@Serializable internal data class Headline(val title: String, val url: String)
@Serializable internal data class FeedEvent(val id: String, val title: String, val at: Long, val allDay: Boolean,
                                          val canvas: CanvasSource? = null, val calendarDate: String? = null)
@Serializable internal data class CalendarFeed(val url: String, val events: List<FeedEvent>, val readAt: Long, val selectedCourse: Long? = null)
@Serializable internal data class Bulletin(val items: List<Headline>, val readAt: Long)
@Serializable internal data class FeedState(
    val sources: Set<String> = emptySet(), val news: Map<String, Bulletin> = emptyMap(),
    val calendars: Map<String, CalendarFeed> = emptyMap(), val quotes: List<Quote> = emptyList(),
    val readingModule: ReadingModule? = null, val mixQuotes: Boolean = false,
)

private val Context.feeds by preferencesDataStore("sakina_phone_feeds")
private val feedKey = stringPreferencesKey("subscriptions")

internal class PhoneFeeds(context: Context) {
    private val store = context.applicationContext.feeds
    val state = store.data.map { decode(it[feedKey]) }.flowOn(Dispatchers.Default)

    suspend fun subscribe(name: String, on: Boolean) = change { state ->
        require(name in newsSources)
        if (on) state.copy(sources = state.sources + name)
        else state.copy(sources = state.sources - name, news = state.news - name)
    }

    suspend fun refreshNews(name: String) = withContext(Dispatchers.IO) {
        val items = readHeadlines(httpsText(newsSources.getValue(name)))
        change { if (name !in it.sources) it else it.copy(news = it.news + (name to Bulletin(items, System.currentTimeMillis()))) }
    }

    suspend fun connect(kind: String, address: String, previous: String?) = withContext(Dispatchers.IO) {
        val board = if (kind == "Trello") trelloBoardAddress(address) else null
        val uri = board ?: requireNotNull(calendarAddress(kind, address)) { "Paste the private calendar feed link from $kind." }
        val events = when {
            board != null -> publicBoardEvents(board) { httpsText(it, limit = 4 * 1024 * 1024, json = true) }
            kind == "Canvas" -> calendarEvents(httpsText(uri, limit = 4 * 1024 * 1024), kind, feedUrl = uri)
            else -> calendarEvents(httpsText(uri), kind)
        }
        change { state ->
            val old = state.calendars[kind]
            if (old?.url != previous) state
            else {
                val selected = old?.takeIf { it.url == uri }?.selectedCourse?.takeIf { id -> events.any { it.canvas?.courseId == id } }
                state.copy(calendars = state.calendars + (kind to CalendarFeed(uri, events, System.currentTimeMillis(), selected)))
            }
        }
    }

    suspend fun selectCanvasCourse(url: String, id: Long?) = change { state ->
        val feed = state.calendars["Canvas"]
        if (feed == null || feed.url != url || (id != null && feed.events.none { it.canvas?.courseId == id })) state
        else state.copy(calendars = state.calendars + ("Canvas" to feed.copy(selectedCourse = id)))
    }

    suspend fun forget(kind: String) = change { it.copy(calendars = it.calendars - kind) }
    suspend fun setQuotes(quotes: List<Quote>) = change { it.copy(quotes = quotes, mixQuotes = false) }
    suspend fun mixQuotes(mix: Boolean) = change { it.copy(mixQuotes = mix) }
    suspend fun setModule(module: ReadingModule?) = change { it.copy(readingModule = module) }

    private suspend fun change(block: (FeedState) -> FeedState) {
        store.edit { it[feedKey] = Json.encodeToString(block(decode(it[feedKey]))) }
    }
    private fun decode(text: String?) = text?.let { Json.decodeFromString<FeedState>(it) } ?: FeedState()
}

internal fun trelloBoardAddress(raw: String): String? {
    if (raw.toByteArray().size >= 2048) return null
    val uri = runCatching { URI(raw.trim()) }.getOrNull() ?: return null
    if (!uri.scheme.equals("https", ignoreCase = true) || !uri.rawAuthority.equals("trello.com", ignoreCase = true)) return null
    val path = Regex("^/b/[A-Za-z0-9]{8}(?=/|$)").find(uri.rawPath)?.value ?: return null
    return "https://trello.com" + path
}

internal class TrelloBoardProblem(message: String) : IllegalArgumentException(message)
@Serializable private data class BoardVisibility(val permissionLevel: String)
@Serializable private data class BoardCard(val id: String, val name: String, val due: String? = null, val dueComplete: Boolean)
private val boardJson = Json { ignoreUnknownKeys = true }

internal suspend fun publicBoardEvents(address: String, read: (String) -> String): List<FeedEvent> {
    val board = requireNotNull(trelloBoardAddress(address))
    val api = "https://api.trello.com/1/boards/" + board.substringAfterLast('/')
    val visibility = try { boardJson.decodeFromString<BoardVisibility>(read("$api/prefs")).permissionLevel }
        catch (e: CancellationException) { throw e }
        catch (_: Exception) { null }
    currentCoroutineContext().ensureActive()
    if (visibility != "public") throw TrelloBoardProblem("Couldn’t verify that this board is public. For a private board, paste its personal calendar link.")
    val cards = try { boardJson.decodeFromString<List<BoardCard>>(read("$api/cards/visible?fields=id,name,due,dueComplete&limit=1000")) }
        catch (e: CancellationException) { throw e }
        catch (_: Exception) { throw TrelloBoardProblem("Couldn’t read this public board’s cards. Try again or use its personal calendar link.") }
    currentCoroutineContext().ensureActive()
    if (cards.size >= 1000) throw TrelloBoardProblem("Use the personal calendar link for a board with 1,000 or more cards.")
    return cards.mapNotNull { card ->
        if (card.id.isBlank() || card.name.isBlank() || card.dueComplete || card.due == null) return@mapNotNull null
        val date = runCatching { OffsetDateTime.parse(card.due).toInstant().toEpochMilli() }.getOrNull() ?: return@mapNotNull null
        FeedEvent(card.id, card.name.take(300), date, false)
    }.sortedWith(compareBy({ it.at }, { it.id }))
}

internal fun calendarAddress(kind: String, raw: String): String? {
    if (raw.length > 2048) return null
    val url = runCatching { URI(raw.trim()) }.getOrNull() ?: return null
    val host = url.host?.lowercase() ?: return null
    if (url.rawUserInfo != null || url.rawFragment != null) return null
    return when (kind) {
        "Trello" -> if (url.scheme in listOf("https", "webcal") && url.port == -1 && host == "trello.com" && url.rawPath.startsWith("/calendar/") && url.rawPath.length > 10)
            "https://" + url.rawAuthority + url.rawPath + (url.rawQuery?.let { "?$it" } ?: "") else null
        "Canvas" -> if (url.scheme.equals("https", true) && url.port in listOf(-1, 443) && url.rawQuery == null && host.contains('.') &&
            host.substringAfterLast('.').firstOrNull()?.isLetter() == true && Regex("/feeds/calendars/user_[A-Za-z0-9_-]{1,200}\\.ics").matches(url.rawPath))
            "https://" + host + url.rawPath else null
        else -> null
    }
}

/** User-triggered reads only. Do not forward a private calendar URL through redirects. */
private fun httpsText(address: String, limit: Int = 2_000_000, json: Boolean = false): String {
    val connection = URI(address).toURL().openConnection() as HttpsURLConnection
    try {
        connection.connectTimeout = 8_000
        connection.readTimeout = 10_000
        connection.instanceFollowRedirects = false
        connection.useCaches = false
        connection.setRequestProperty("User-Agent", "Sakina RSS and calendar reader")
        if (json) connection.setRequestProperty("Accept", "application/json")
        require(connection.responseCode == 200 && connection.url.toString() == address && connection.contentLengthLong <= limit)
        if (json) require(connection.contentType?.substringBefore(';')?.trim().equals("application/json", ignoreCase = true))
        val bytes = connection.inputStream.use { it.readNBytes(limit + 1) }
        require(bytes.size <= limit)
        return Charsets.UTF_8.newDecoder().decode(java.nio.ByteBuffer.wrap(bytes)).toString().removePrefix("\uFEFF")
    } finally {
        connection.disconnect()
    }
}

internal fun readHeadlines(xml: String): List<Headline> {
    require(!xml.contains("<!DOCTYPE", true) && !xml.contains("<!ENTITY", true) && '\u0000' !in xml)
    val document = DocumentBuilderFactory.newInstance().apply {
        isNamespaceAware = true
        isExpandEntityReferences = false
        runCatching { setFeature("http://apache.org/xml/features/disallow-doctype-decl", true) }
    }.newDocumentBuilder().parse(InputSource(StringReader(xml)))
    val root = document.documentElement.localName
    require(root in listOf("rss", "feed", "RDF"))
    val items = document.getElementsByTagNameNS("*", if (root == "feed") "entry" else "item")
    return buildList {
        for (index in 0 until items.length) {
            val entry = items.item(index) as Element
            val children = (0 until entry.childNodes.length).mapNotNull { entry.childNodes.item(it) as? Element }
            val title = children.firstOrNull { it.localName == "title" }?.textContent?.trim().orEmpty()
            val link = children.firstOrNull { it.localName == "link" && it.getAttribute("rel") in listOf("", "alternate") } ?: continue
            val url = runCatching { URI(link.getAttribute("href").ifBlank { link.textContent.trim() }) }.getOrNull() ?: continue
            if (title.isNotEmpty() && url.scheme == "https" && url.host != null && url.rawUserInfo == null)
                add(Headline(title.take(300), url.toString()))
            if (size >= 8) break
        }
    }
}

internal fun calendarEvents(text: String, kind: String, zone: ZoneId = ZoneId.systemDefault(), feedUrl: String? = null): List<FeedEvent> {
    require('\u0000' !in text)
    val lines = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "").trim().lines()
    require(lines.firstOrNull() == "BEGIN:VCALENDAR" && lines.lastOrNull() == "END:VCALENDAR")
    val canvasHost = feedUrl?.let { URI(requireNotNull(calendarAddress("Canvas", it))).host }
    val events = linkedMapOf<String, FeedEvent>()
    val fields = mutableMapOf<String, String>()
    val components = mutableListOf<String>()
    var versionSeen = false
    var ambiguous = false
    var ambiguousLink = false
    val timeFormat = DateTimeFormatter.ofPattern("uuuuMMdd'T'HHmmss").withResolverStyle(ResolverStyle.STRICT)
    fun addEvent() {
        if (ambiguous) return
        val id = fields["UID"]?.takeIf { it.isNotBlank() } ?: return
        if (fields["STATUS"].equals("CANCELLED", true)) { events.remove(id); return }
        if (kind == "Canvas" && !id.matches(Regex("event-(assignment|assignment-override|sub-assignment)-[1-9][0-9]*"))) return
        val start = fields["DTSTART"] ?: return
        val allDay = start.length == 8
        val calendarDate = if (allDay) {
            runCatching { LocalDate.parse(start, DateTimeFormatter.BASIC_ISO_DATE) }.getOrNull() ?: return
        } else null
        val date = runCatching {
            if (calendarDate != null) calendarDate.atStartOfDay(zone)
            else LocalDateTime.parse(start.removeSuffix("Z"), timeFormat).atZone(
                if (start.endsWith("Z")) ZoneOffset.UTC else fields["TZID"]?.let(ZoneId::of) ?: zone)
        }.getOrNull() ?: return
        val title = fields["SUMMARY"]?.let(::unescapeCalendarText)?.trim()?.takeIf { it.isNotEmpty() } ?: return
        val at = date.toInstant().toEpochMilli()
        val assignment = if (canvasHost != null && !ambiguousLink) fields["URL"]?.let {
            canvasAssignment(canvasHost, id, title, it, fields.getValue("DATE_PROPERTY"), start, at, allDay)
        } else null
        val row = assignment ?: FeedEvent(id, title.take(300), at, allDay)
        events[id] = if (kind == "Canvas" && calendarDate != null) row.copy(calendarDate = calendarDate.toString()) else row
    }
    for (line in lines.subList(1, lines.lastIndex)) when {
        line.startsWith("BEGIN:") -> {
            val component = line.substringAfter(':')
            require(component.isNotEmpty() && component != "VCALENDAR" && components.size < 8)
            if (components.isEmpty() && component == "VEVENT") { fields.clear(); ambiguous = false; ambiguousLink = false }
            components.add(component)
        }
        line.startsWith("END:") -> {
            require(components.isNotEmpty() && components.removeAt(components.lastIndex) == line.substringAfter(':'))
            if (components.isEmpty() && line == "END:VEVENT") addEvent()
        }
        components.isEmpty() && line == "VERSION:2.0" -> versionSeen = true
        components.size == 1 && components.first() == "VEVENT" && ':' in line -> {
            val property = line.substringBefore(':')
            val keys = property.split(';')
            if (keys.first() in listOf("UID", "SUMMARY", "STATUS", "DTSTART", "URL")) {
                if (fields.put(keys.first(), line.substringAfter(':')) != null && canvasHost != null) {
                    if (keys.first() == "URL") ambiguousLink = true else ambiguous = true
                }
            }
            if (keys.first() == "DTSTART") {
                fields["DATE_PROPERTY"] = property
                keys.firstOrNull { it.startsWith("TZID=") }?.let { fields["TZID"] = it.removePrefix("TZID=").trim('"') }
            }
        }
    }
    require(components.isEmpty() && (canvasHost == null || versionSeen))
    return (if (canvasHost == null) events.values else mergeCanvasOverrides(events.values)).sortedBy { it.at }
}
