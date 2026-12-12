package io.abbasi.daybook.mood.importer

import io.abbasi.daybook.mood.backup.MoodLists
import io.abbasi.daybook.mood.hashedUid
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject

/** The Kotlin reader against the reference reader's answers in server/testdata/daylio/ (MOOD_SPEC §5.2, §5.5). */
class DaylioCsvHostTest {
    private val dir = File("../server/testdata/daylio")
    private val json = Json { ignoreUnknownKeys = true }
    private fun read(name: String) = readDaylioCsv(File(dir, name).readBytes(), IMP)

    @Test
    fun theReferenceAnswersForEveryFixture() {
        for (name in listOf("export", "variants", "scale-order")) {
            val mood = json.parseToJsonElement(File(dir, "$name.mood.json").readText()).jsonObject.getValue("mood")
            assertEquals(json.decodeFromJsonElement(MoodLists.serializer(), mood), read("$name.csv").lists, name)
        }
    }

    @Test
    fun countsAsTheReferenceReaderCountsThem() {
        assertEquals(DaylioReport(rows = 12), read("export.csv").report)
        // A title line, no BOM, 24-hour times, one weekday wrong, a bad date, 25:00, a short row, scale parts without
        // NBSP, twice in a row and out of range; "reading" and "Reading" are one activity.
        assertEquals(DaylioReport(rows = 6, unreadable = 3, weekdayMismatch = 1, scalePartsSkipped = 3, caseMerged = 1), read("variants.csv").report)
        val eight = read("older-8col.csv").lists
        assertEquals(2, eight.entries.size)
        assertEquals(emptyList(), eight.scales)
    }

    @Test
    fun refusalsNamePositionsNeverText() {
        mapOf(
            "older-2018.csv" to OLDER_FORMAT,
            "not-daylio.csv" to NOT_DAYLIO,
            "pipe-in-name.csv" to "Activity 2 has a | in its name. Rename it in Daylio and export again.",
            "bad-scale-name.csv" to "Scale 2 has characters other than letters and spaces in its name. Rename it in Daylio and export again.",
            "bad-step-label.csv" to "Scale 1 has a step name with a number, | or :. Rename it in Daylio and export again.",
            "unknown-mood.csv" to "Daylio mood \"calm\" isn't rad, good, meh, bad or awful. Add the .daylio backup so Daybook knows its level.",
        ).forEach { (name, line) -> assertEquals(line, assertFailsWith<DaylioRefused>(name) { read(name) }.message, name) }
        assertEquals(NOT_DAYLIO, assertFailsWith<DaylioRefused> { readDaylioCsv(byteArrayOf(0xC3.toByte(), 0x28), IMP) }.message)
    }

    @Test
    fun timesAsTheReferenceReadsThem() {
        mapOf(
            "12:05 AM" to 5, "12:30 PM" to 750, "9:41 PM" to 1301, "1:00 am" to 60, "00:05" to 5, "21:41" to 1301, "7:05" to 425,
            "9:41 PM" to 1301, "25:00" to null, "13:00 PM" to null, "0:30 AM" to null, "9:60 PM" to null, "9 PM" to null,
        ).forEach { (text, want) -> assertEquals(want, minute(text), text) }
    }

    @Test
    fun csvQuotingAsPythonsModule() {
        assertEquals(
            listOf(listOf("a", "b \"q\"", ""), emptyList(), listOf("x\ny", "z\"w"), listOf("open to the end\n")),
            csvRecords("a,\"b \"\"q\"\"\",\"\"\r\n\nx\n\"x\ny\",z\"w\n\"open to the end\n").let { listOf(it[0], it[1], it[3], it[4]) },
        )
    }

    @Test
    fun theKnownUidAnswer() = assertEquals("clb4goozhh7p", hashedUid("activity", "reading"))

    companion object {
        const val IMP = 1_790_000_000_000L
    }
}
