package org.myfastingapp.app

import androidx.datastore.preferences.core.preferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
import java.io.File
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Test
import org.myfastingapp.app.data.*

class RuneTransferTest {
    @Test fun onlyPortableFieldsLeaveTheSource() {
        val fixture = Json.parseToJsonElement(File("../server/testdata/rune-transfer.json").readText()).jsonObject
        val prefs = preferencesOf(
            stringPreferencesKey("statement") to fixture.getValue("statement").toString(),
            stringPreferencesKey("balances") to fixture.getValue("balances").toString(),
            stringPreferencesKey("portfolio_v1") to fixture.getValue("portfolio").toString(),
            stringPreferencesKey("today_settings") to fixture.getValue("settings").toString(),
            stringPreferencesKey("today_choices") to fixture.getValue("choices").toString(),
            stringPreferencesKey("notes") to """[{"title":"Agenda.md","body":"A study group","source":"content://private"}]""",
            stringPreferencesKey("vault_folder") to "content://private",
            stringPreferencesKey("phone_ai_activity") to "private",
            stringPreferencesKey("today_example_choices") to "private",
        )
        val task = PhoneTask("2d4a8fd1-2cdd-4228-b317-4a49fdd88186", "Print handouts")
        val feeds = FeedState(sources = setOf("BBC News"), calendars = mapOf("Trello" to CalendarFeed("private", emptyList(), 42)))
        val json = encodeRuneTransfer(fixture.getValue("journal").toString(), listOf(task), prefs, feeds, null)
        assertFalse(json.contains("private"))
        assertEquals(fixture, Json.parseToJsonElement(json))
    }
}
