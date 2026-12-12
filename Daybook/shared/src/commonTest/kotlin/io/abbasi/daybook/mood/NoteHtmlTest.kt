package io.abbasi.daybook.mood

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertSame
import kotlin.test.assertTrue

class NoteHtmlTest {
    @Test
    fun lineBreaksComeFromBrDivPAndRawBreaks() {
        assertEquals("Walked after dinner.\nEarly night.", noteText("Walked after dinner.<br>Early night."))
        assertEquals("a\nb\nc", noteText("a<BR/>b<br />c"))
        assertEquals("one\ntwo", noteText("<div>one</div><div>two</div>"))
        assertEquals("one\ntwo", noteText("<p>one</p><p>two</p>"))
        assertEquals("one\ntwo\nthree\nfour", noteText("one\ntwo\r\nthree\rfour"))
        assertEquals("a\n\nb", noteText("a<br><br>b"))
    }

    @Test
    fun entitiesAreDecodedAndAPlainAmpersandStays() {
        assertEquals("Tea & cake <3 \"x\" 'y' é", noteText("Tea &amp; cake &lt;3 &quot;x&quot; &#39;y&#39; &#233;"))
        assertEquals("Tea time", noteText("Tea&nbsp;time"))
        assertEquals("R&D & more", noteText("R&D & more"))
        assertEquals("&bogus; stays", noteText("&bogus; stays"))
        assertEquals("🌙 &#x1F319; as hex", noteText("&#127769; &amp;#x1F319; as hex"))
        assertEquals("🌙", noteText("&#x1F319;"))
    }

    @Test
    fun aLiteralNoBreakSpaceEmojiAndArabicStayAsTheyAre() {
        val text = "more, a pause 🌙 الحمد لله"
        assertEquals(text, noteText(text))
    }

    @Test
    fun formattingShowsAsSpansAndListsAsNumbersAndBullets() {
        val html = "<div><b>Lunch</b> outside.</div><ol><li>one</li><li>two</li></ol>Tea&nbsp;time &amp; more"
        assertEquals("Lunch outside.\n1. one\n2. two\nTea time & more", noteText(html))
        assertEquals(
            listOf(NoteSpan("Lunch", bold = true), NoteSpan(" outside.\n1. one\n2. two\nTea time & more")),
            noteSpans(html),
        )
        assertEquals("• a\n• b\nafter", noteText("<ul><li>a</li><li>b</li></ul>after"))
        assertEquals(
            listOf(NoteSpan("i", italic = true), NoteSpan("u", underline = true), NoteSpan("s", strike = true), NoteSpan("e", italic = true)),
            noteSpans("<em>i</em><u>u</u><del>s</del><i>e</i>"),
        )
    }

    @Test
    fun unknownTagsAreDroppedAndTheirTextKept() {
        assertEquals("big red", noteText("<span style=\"x\">big</span> <font color=red>red</font>"))
        assertEquals("a < b and c > d", noteText("a < b and c > d"))
    }

    @Test
    fun onlyBoldItalicsUnderlineStrikeAndListsCountAsFormatting() {
        assertTrue(noteHasFormatting("<b>x</b>"))
        assertTrue(noteHasFormatting("<ol><li>x</li></ol>"))
        assertTrue(noteHasFormatting("<STRONG>x</STRONG>"))
        assertFalse(noteHasFormatting("a<br>b<div>c</div>"))
        assertFalse(noteHasFormatting("<body>x</body>")) // not <b>
        assertFalse(noteHasFormatting("I <3 soup"))
    }

    @Test
    fun aDaybookNoteEscapesOnlyAngleBracketsAndKeepsAPlainAmpersand() {
        assertEquals("Fish & chips &lt;3<br>Early night.", plainToNoteHtml("Fish & chips <3\nEarly night."))
        assertEquals("a<br>b<br>c", plainToNoteHtml("a\r\nb\rc"))
        assertEquals("Fish & chips <3\nEarly night.", noteText(plainToNoteHtml("Fish & chips <3\nEarly night.")))
    }

    @Test
    fun anUneditedNoteKeepsItsExactBytes() {
        val daylio = "<div><b>Lunch</b> outside.</div>Tea&nbsp;time &amp; more"
        assertSame(daylio, editedNoteHtml(daylio, noteText(daylio)))
        assertEquals("Lunch outside.<br>Tea time & more, then home", editedNoteHtml(daylio, noteText(daylio) + ", then home"))
    }

    @Test
    fun aTwentyKilobyteNoteReadsThrough() {
        val html = (1..2_000).joinToString("<br>") { "line $it &amp; more" }
        assertEquals((1..2_000).joinToString("\n") { "line $it & more" }, noteText(html))
    }
}
