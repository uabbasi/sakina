package io.abbasi.daybook.mood

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlinx.datetime.LocalDateTime
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject

/** The mood rows against the shared fixture server/testdata/backup-v4.json, which the Python tests read too. */
class MoodFixtureHostTest {
    private val json = Json { ignoreUnknownKeys = true }
    private val mood = json.parseToJsonElement(File("../server/testdata/backup-v4.json").readText()).jsonObject.getValue("mood").jsonObject
    private inline fun <reified T> rows(key: String): List<T> = json.decodeFromString(mood.getValue(key).toString())

    private val moods = rows<Mood>("moods")
    private val activities = rows<Activity>("activities")
    private val scales = rows<Scale>("scales")
    private val entries = rows<MoodEntry>("entries")

    @Test
    fun everyRowKindReadsFromTheFixture() {
        assertEquals(6, moods.size)
        assertEquals(3, rows<ActivityGroup>("groups").size)
        assertEquals(9, activities.size)
        assertEquals(5, scales.size)
        assertEquals(1, rows<Goal>("goals").size)
        assertEquals(7, entries.size)
        assertEquals(DEFAULT_MOODS, moods.filter { it.isDefault })
        assertEquals(listOf(Scale.TEXT, Scale.TEXT, Scale.NUMBER, Scale.NUMBER, Scale.TIME), scales.map { it.type })
        assertEquals(1..10, scales.first { it.name == "Stress" }.range)
    }

    @Test
    fun theFixturesBadRowsAreExactlyTheOnesTheRulesRefuse() {
        // The Python reader skips the unknown mood (eg…) and drops a dangling activity and Stress 0 from eb….
        val now = LocalDateTime(2026, 10, 12, 0, 0)
        val refused = entries.associate { it.uid to entryProblem(it, now, moods, activities, scales) }.filterValues { it != null }
        assertEquals(mapOf("eb2kq7m2zaab" to "An activity is missing. Try again.", "eg2kq7m2zaag" to "Pick a mood."), refused)
    }

    @Test
    fun twoActivitiesWithTheSameNameAreAllowedInTheDataButNotTheEditor() {
        assertEquals(2, activities.count { it.name == "walk" })
        assertEquals("You already have walk.", activityNameProblem("Walk", activities))
    }

    @Test
    fun theNotesDisplayAsTheSpecSays() {
        val byUid = entries.associateBy { it.uid }
        assertEquals("Walked after dinner.\nTea & cake <3\nEarly night.", noteText(byUid.getValue("ea2kq7m2zaaa").noteHtml))
        val formatted = byUid.getValue("ee2kq7m2zaae").noteHtml
        assertTrue(noteHasFormatting(formatted))
        assertEquals("Lunch outside.\n1. one\n2. two\nTea time & more, a pause 🌙 الحمد لله", noteText(formatted))
    }

    @Test
    fun roomConvertersRoundTrip() {
        val c = MoodConverters()
        val uids = linkedSetOf("b", "a", "c")
        assertEquals("b a c", c.uidsToText(uids))
        assertEquals(uids.toList(), c.textToUids("b a c").toList())
        assertEquals(emptySet(), c.textToUids(""))
        val values = mapOf("senrg" to 3, "ssleep" to 450)
        assertEquals(values, c.textToValues(c.valuesToText(values)))
        val steps = listOf("Very low", "OK", "Full")
        assertEquals(steps, c.textToList(c.listToText(steps)))
    }

    @Test
    fun everyStarterIconHasADrawing() {
        starterSet().second.forEach { assertNotNull(activityIcon(it.icon), it.icon) }
        assertNull(activityIcon(""))
        assertNull(activityIcon("not_an_icon"))
    }
}
