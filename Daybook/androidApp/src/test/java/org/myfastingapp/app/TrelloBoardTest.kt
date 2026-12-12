package org.myfastingapp.app

import java.time.Instant
import kotlin.test.*
import kotlinx.coroutines.runBlocking
import org.junit.Test
import org.myfastingapp.app.data.TrelloBoardProblem
import org.myfastingapp.app.data.publicBoardEvents
import org.myfastingapp.app.data.trelloBoardAddress

class TrelloBoardTest {
    private val board = "https://trello.com/b/ab12CD34"
    private val api = "https://api.trello.com/1/boards/ab12CD34"
    private val card = """{"id":"a","name":"Print maps","due":"2031-08-05T18:30:00.123Z","dueComplete":false}"""

    @Test fun canonicallyAcceptsOnlyTrelloBoardLinks() {
        assertEquals(board, trelloBoardAddress("$board/field-notes?tracking=fixture#card"))
        for (invalid in listOf("http://trello.com/b/ab12CD34", "https://trello.com.example/b/ab12CD34",
            "https://person@trello.com/b/ab12CD34", "https://trello.com:443/b/ab12CD34", "${board}x",
            "https://trello.com/b/ab12%4334", "https://trello.com/c/ab12CD34", "https://trello.com/calendar/example")) {
            assertNull(trelloBoardAddress(invalid))
        }
    }

    @Test fun checksVisibilityBeforeRequestingVisibleCardFields() = runBlocking {
        val requests = mutableListOf<String>()
        val events = publicBoardEvents("$board/ignored?tracking=fixture") { url ->
            requests += url
            if (url.endsWith("/prefs")) """{"permissionLevel":"public","comments":"members"}"""
            else """[$card,{"id":"b","name":"Finished","due":"2031-08-05T08:30:00Z","dueComplete":true},
                {"id":"u","name":"Undated","due":null,"dueComplete":false},
                {"id":"m","name":"Bad date","due":"2031-08-35","dueComplete":false}]"""
        }
        assertEquals(listOf("$api/prefs", "$api/cards/visible?fields=id,name,due,dueComplete&limit=1000"), requests)
        assertEquals("Print maps", events.single().title)
        assertEquals(Instant.parse("2031-08-05T18:30:00.123Z").toEpochMilli(), events.single().at)
        assertFalse(events.single().allDay)
    }

    @Test fun stopsOnPrivateOrUnverifiableBoardsAndTruncatedPages() = runBlocking {
        for (prefs in listOf("""{"permissionLevel":"private"}""", """{"permissionLevel":"org"}""", "bad response")) {
            val urls = mutableListOf<String>()
            val error = assertFailsWith<TrelloBoardProblem> { publicBoardEvents(board) { url -> urls += url; prefs } }
            assertEquals(listOf("$api/prefs"), urls)
            assertTrue(error.message.orEmpty().contains("personal calendar"))
        }
        val fullPage = List(1000) { card }.joinToString(",", "[", "]")
        val tooLarge = assertFailsWith<TrelloBoardProblem> {
            publicBoardEvents(board) { if (it.endsWith("/prefs")) """{"permissionLevel":"public"}""" else fullPage }
        }
        assertTrue(tooLarge.message.orEmpty().contains("1,000"))
    }
}
