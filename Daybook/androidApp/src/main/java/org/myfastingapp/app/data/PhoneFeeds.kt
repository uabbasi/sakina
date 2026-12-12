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
import kotlinx.coroutines.Dispatchers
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

@Serializable internal data class Quote(val text: String, val credit: String, val link: String? = null)
internal val includedQuotes = listOf(
    Quote("Only that day dawns to which we are awake.", "Henry David Thoreau · Walden", "https://digitalthoreau.org/walden/fluid/text/18.html"),
    Quote("I exist as I am, that is enough", "Walt Whitman · Song of Myself, §20", "https://whitmanarchive.org/item/ppp.01663_01690"),
    Quote("Forever – is composed of Nows –", "Emily Dickinson · Poem 690", "https://www.poetryfoundation.org/poems/52202/forever-is-composed-of-nows-690"),
)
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
@Serializable internal data class FeedEvent(val id: String, val title: String, val at: Long, val allDay: Boolean)
@Serializable internal data class CalendarFeed(val url: String, val events: List<FeedEvent>, val readAt: Long)
@Serializable internal data class Bulletin(val items: List<Headline>, val readAt: Long)
@Serializable internal data class FeedState(
    val sources: Set<String> = emptySet(), val news: Map<String, Bulletin> = emptyMap(),
    val calendars: Map<String, CalendarFeed> = emptyMap(), val quotes: List<Quote> = emptyList(),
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
        val uri = requireNotNull(calendarAddress(kind, address)) { "Paste the private calendar feed link from $kind." }
        val events = calendarEvents(httpsText(uri), kind)
        change { state ->
            if (state.calendars[kind]?.url != previous) state
            else state.copy(calendars = state.calendars + (kind to CalendarFeed(uri, events, System.currentTimeMillis())))
        }
    }

    suspend fun forget(kind: String) = change { it.copy(calendars = it.calendars - kind) }
    suspend fun setQuotes(quotes: List<Quote>) = change { it.copy(quotes = quotes) }

    private suspend fun change(block: (FeedState) -> FeedState) {
        store.edit { it[feedKey] = Json.encodeToString(block(decode(it[feedKey]))) }
    }
    private fun decode(text: String?) = text?.let { Json.decodeFromString<FeedState>(it) } ?: FeedState()
}

internal fun calendarAddress(kind: String, raw: String): String? {
    if (raw.length > 2048) return null
    val url = runCatching { URI(raw.trim()) }.getOrNull() ?: return null
    val host = url.host?.lowercase() ?: return null
    if (url.rawUserInfo != null || url.rawFragment != null) return null
    return when (kind) {
        "Trello" -> if (url.scheme in listOf("https", "webcal") && url.port == -1 && host == "trello.com" && url.rawPath.startsWith("/calendar/") && url.rawPath.length > 10)
            "https://" + url.rawAuthority + url.rawPath + (url.rawQuery?.let { "?$it" } ?: "") else null
        "Canvas" -> if (url.scheme == "https" && url.port in listOf(-1, 443) && url.rawQuery == null && host.contains('.') &&
            host.substringAfterLast('.').firstOrNull()?.isLetter() == true && Regex("/feeds/calendars/user_[A-Za-z0-9_-]{1,200}\\.ics").matches(url.rawPath))
            "https://" + host + url.rawPath else null
        else -> null
    }
}

/** User-triggered reads only. Do not forward a private calendar URL through redirects. */
private fun httpsText(address: String): String {
    val connection = URI(address).toURL().openConnection() as HttpsURLConnection
    try {
        connection.connectTimeout = 8_000
        connection.readTimeout = 10_000
        connection.instanceFollowRedirects = false
        connection.useCaches = false
        connection.setRequestProperty("User-Agent", "Sakina RSS and calendar reader")
        require(connection.responseCode == 200 && connection.contentLengthLong <= 2_000_000)
        val bytes = connection.inputStream.use { it.readNBytes(2_000_001) }
        require(bytes.size <= 2_000_000)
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

internal fun calendarEvents(text: String, kind: String, zone: ZoneId = ZoneId.systemDefault()): List<FeedEvent> {
    val lines = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "").trim().lines()
    require(lines.firstOrNull() == "BEGIN:VCALENDAR" && lines.lastOrNull() == "END:VCALENDAR")
    val events = linkedMapOf<String, FeedEvent>()
    val fields = mutableMapOf<String, String>()
    var depth = 0
    val timeFormat = DateTimeFormatter.ofPattern("uuuuMMdd'T'HHmmss").withResolverStyle(ResolverStyle.STRICT)
    fun addEvent() {
        val id = fields["UID"]?.takeIf { it.isNotBlank() } ?: return
        if (fields["STATUS"].equals("CANCELLED", true)) { events.remove(id); return }
        if (kind == "Canvas" && !id.matches(Regex("event-(assignment|assignment-override|sub-assignment)-[1-9][0-9]*"))) return
        val start = fields["DTSTART"] ?: return
        val allDay = start.length == 8
        val date = runCatching {
            if (allDay) LocalDate.parse(start, DateTimeFormatter.BASIC_ISO_DATE).atStartOfDay(zone)
            else LocalDateTime.parse(start.removeSuffix("Z"), timeFormat).atZone(
                if (start.endsWith("Z")) ZoneOffset.UTC else fields["TZID"]?.let(ZoneId::of) ?: zone)
        }.getOrNull() ?: return
        val title = fields["SUMMARY"]?.replace(Regex("""\\([,;\\])"""), "$1")?.replace(Regex("""\\[nN]"""), " ")?.trim()?.take(300).orEmpty()
        if (title.isNotEmpty()) events[id] = FeedEvent(id, title, date.toInstant().toEpochMilli(), allDay)
    }
    for (line in lines) when {
        depth == 0 && line == "BEGIN:VEVENT" -> { fields.clear(); depth = 1 }
        depth == 0 -> Unit
        depth == 1 && line == "END:VEVENT" -> { addEvent(); depth = 0 }
        line.startsWith("BEGIN:") -> depth++
        line.startsWith("END:") -> { require(depth > 1); depth-- }
        depth == 1 && ':' in line -> {
            val keys = line.substringBefore(':').split(';')
            if (keys.first() in listOf("UID", "SUMMARY", "STATUS", "DTSTART")) fields[keys.first()] = line.substringAfter(':')
            if (keys.first() == "DTSTART") keys.firstOrNull { it.startsWith("TZID=") }?.let { fields["TZID"] = it.removePrefix("TZID=").trim('"') }
        }
    }
    require(depth == 0)
    return events.values.sortedBy { it.at }
}
