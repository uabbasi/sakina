package io.abbasi.daybook.mood

// The note HTML subset (MOOD_SPEC §4.1): how notes are stored, displayed and exported.
// - Line breaks are <br>; <div>, <p> and a raw line break are line breaks too.
// - <b>/<strong>, <i>/<em>, <u>, <s>/<strike>/<del> style text; <ol>/<ul>/<li> show as numbers and bullets.
// - Entities (&nbsp; &amp; &lt; &gt; &quot; &#39; &#NNN;) are decoded for display; unknown tags are dropped and
//   their text kept; a literal U+00A0 stays as it is.
// - A note written in Daybook is stored with only < and > escaped and line breaks as <br>. A & stays a plain &,
//   because the reporting tool shows notes without decoding them.
// - A note that isn't edited keeps its exact bytes; an edited one is stored in the plain form.

/** One run of a note's text with its formatting, for display. Line breaks are "\n" inside [text]. */
data class NoteSpan(
    val text: String,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val strike: Boolean = false,
)

private val TOKEN = Regex("""<(/?)([A-Za-z][A-Za-z0-9]*)\b[^<>]*>|&(#[0-9]{1,7}|#[xX][0-9A-Fa-f]{1,6}|[A-Za-z]+);|\r\n|\r|\n""")
private val FORMATTING = Regex("""<\s*/?\s*(b|strong|i|em|u|s|strike|del|ol|ul|li)\b""", RegexOption.IGNORE_CASE)
private val NAMED = mapOf("nbsp" to " ", "amp" to "&", "lt" to "<", "gt" to ">", "quot" to "\"", "apos" to "'")

/** The note as styled runs, for the entry list and the sheet. */
fun noteSpans(html: String): List<NoteSpan> {
    val out = StringBuilder()
    val spans = ArrayList<NoteSpan>()
    var bold = 0
    var italic = 0
    var underline = 0
    var strike = 0
    val lists = ArrayList<IntArray>() // per open list: [ordered (1/0), items so far]
    var breakBeforeText = false

    fun style(text: String) = NoteSpan(text, bold > 0, italic > 0, underline > 0, strike > 0)
    fun emit(text: String) {
        if (text.isEmpty()) return
        if (breakBeforeText && text != "\n") {
            breakBeforeText = false
            if (out.isNotEmpty() && out.last() != '\n') emit("\n")
        }
        out.append(text)
        val last = spans.lastOrNull()
        val next = style(text)
        if (last != null && last.copy(text = "") == next.copy(text = "")) spans[spans.size - 1] = last.copy(text = last.text + text)
        else spans += next
    }
    fun newLine() {
        if (out.isNotEmpty() && out.last() != '\n') emit("\n")
    }

    var at = 0
    for (m in TOKEN.findAll(html)) {
        emit(html.substring(at, m.range.first))
        at = m.range.last + 1
        val (slash, tag, entity) = m.destructured
        when {
            entity.isNotEmpty() -> emit(decodeEntity(entity) ?: m.value)
            tag.isEmpty() -> emit("\n") // a raw line break
            else -> {
                val open = slash.isEmpty()
                val delta = if (open) 1 else -1
                when (tag.lowercase()) {
                    "br" -> emit("\n")
                    "div", "p" -> if (open) newLine() else breakBeforeText = true
                    "b", "strong" -> bold = maxOf(0, bold + delta)
                    "i", "em" -> italic = maxOf(0, italic + delta)
                    "u" -> underline = maxOf(0, underline + delta)
                    "s", "strike", "del" -> strike = maxOf(0, strike + delta)
                    "ul", "ol" -> if (open) {
                        newLine()
                        lists += intArrayOf(if (tag.equals("ol", ignoreCase = true)) 1 else 0, 0)
                    } else {
                        lists.removeLastOrNull()
                        breakBeforeText = true
                    }
                    "li" -> if (open) {
                        newLine()
                        breakBeforeText = false
                        val list = lists.lastOrNull()
                        if (list != null && list[0] == 1) emit("${++list[1]}. ") else emit("• ")
                    }
                    else -> Unit // unknown tags are dropped; their text stays
                }
            }
        }
    }
    emit(html.substring(at))
    return spans
}

/** The note's words with tags removed and entities decoded: for search, excerpts, and the plain-text editor. */
fun noteText(html: String): String = noteSpans(html).joinToString("") { it.text }

/** True when the note has bold, italics, underline, strikethrough or lists, which editing turns into plain text. */
fun noteHasFormatting(html: String): Boolean = FORMATTING.containsMatchIn(html)

/** The stored form of a note written in Daybook: < and > escaped, line breaks as <br>, & left plain. */
fun plainToNoteHtml(text: String): String =
    text.replace("<", "&lt;").replace(">", "&gt;").replace(Regex("\r\n|\r|\n"), "<br>")

/** What to store after the note editor closed with [text]: the original bytes when nothing changed. */
fun editedNoteHtml(originalHtml: String, text: String): String =
    if (text == noteText(originalHtml)) originalHtml else plainToNoteHtml(text)

private fun decodeEntity(entity: String): String? {
    if (!entity.startsWith("#")) return NAMED[entity.lowercase()]
    val code = if (entity[1] == 'x' || entity[1] == 'X') entity.drop(2).toIntOrNull(16) else entity.drop(1).toIntOrNull()
    if (code == null || code == 0 || code > 0x10FFFF || code in 0xD800..0xDFFF) return null
    return if (code < 0x10000) code.toChar().toString()
    else {
        val v = code - 0x10000
        charArrayOf((0xD800 + (v shr 10)).toChar(), (0xDC00 + (v and 0x3FF)).toChar()).concatToString()
    }
}
