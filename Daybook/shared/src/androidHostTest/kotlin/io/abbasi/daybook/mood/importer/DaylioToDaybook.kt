package io.abbasi.daybook.mood.importer

import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.backup.MoodLists
import io.abbasi.daybook.mood.backup.moodJson
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.datetime.TimeZone
import kotlinx.datetime.toLocalDateTime
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlin.time.Instant

/**
 * The menlo route (MOOD_SPEC §5.10): the phone's own import, run on an empty phone, written as a v4 file with only mood
 * data and no settings object. bin/daylio-to-daybook.sh runs [writeFile] with DAYLIO_CSV, DAYLIO_OUT and optionally
 * DAYLIO_BACKUP (a .daylio) and DAYLIO_IMPORTED_AT (epoch ms) set; without DAYLIO_CSV it does nothing.
 */
class DaylioToDaybook {
    @Test
    fun writeFile() {
        fun env(name: String) = System.getenv(name)?.takeIf { it.isNotEmpty() }
        val csv = env("DAYLIO_CSV") ?: return
        val out = File(env("DAYLIO_OUT")!!)
        val importedAt = env("DAYLIO_IMPORTED_AT")?.toLong() ?: System.currentTimeMillis()
        val zone = TimeZone.currentSystemDefault()
        val report = try {
            // The .daylio is the zip Daylio exports; the backup.daylio inside it, unzipped, would read as a CSV.
            val backup = env("DAYLIO_BACKUP")?.let { path ->
                File(path).inputStream().use { readDaylioPick(path, it) }.backup ?: throw DaylioRefused("${File(path).name} isn't a .daylio zip.")
            }
            val files = DaylioFiles(File(csv).readBytes(), backup, File(csv).name)
            val plan = emptyPhone(files, importedAt, zone)
            out.writeText(document(plan.writes, importedAt).toString())
            val r = plan.export.report
            // Counts only: never a name or a note (§4.7).
            listOf(
                "rows ${r.rows}", "unreadable ${r.unreadable}", "weekdayMismatch ${r.weekdayMismatch}", "scalePartsSkipped ${r.scalePartsSkipped}",
                "caseMerged ${r.caseMerged}", "entries ${plan.entries}", "days ${plan.days}", "activities ${plan.activities}",
                "archived ${plan.archived}", "scales ${plan.scales}", "goals ${plan.goals}", "favorites ${plan.writes.entries.count { it.favorite }}",
                "streak ${plan.streak}", "futureRows ${plan.futureRows}",
            ).joinToString(" · ")
        } catch (e: DaylioRefused) {
            "refused: ${e.message}"
        }
        File("${out.path}.counts").writeText(report + "\n")
    }

    /** The phone's import against an empty phone gives the reference reader's rows, icons aside. */
    @Test
    fun onAnEmptyPhoneTheImportIsTheReadersAnswer() {
        val dir = File("../server/testdata/daylio")
        for (name in listOf("export", "variants", "scale-order")) {
            val plan = emptyPhone(DaylioFiles(File(dir, "$name.csv").readBytes()), IMP, TimeZone.UTC)
            val want = json.decodeFromJsonElement(MoodLists.serializer(), json.parseToJsonElement(File(dir, "$name.mood.json").readText()).jsonObject.getValue("mood"))
            val got = plan.writes.copy(activities = plan.writes.activities.map { it.copy(icon = "") })
            assertEquals(want, got, name)
            assertEquals(moodJson(json, want), document(got, IMP).getValue("mood"), name) // the file the script writes
        }
    }

    private fun emptyPhone(files: DaylioFiles, importedAt: Long, zone: TimeZone): ImportPlan {
        val export = daylioExport(files, importedAt, zone)
        // "Today" is the import time's date, so no row counts as dated ahead.
        val today = Instant.fromEpochMilliseconds(maxOf(importedAt, System.currentTimeMillis())).toLocalDateTime(zone).date
        return planImport(MoodLists(), MoodPrefs(), export, today, importedAt, zone)
    }

    private fun document(lists: MoodLists, at: Long) = JsonObject(
        mapOf(
            "schemaVersion" to JsonPrimitive(4), "exportedAtEpochMillis" to JsonPrimitive(at),
            "sessions" to JsonArray(emptyList()), "weights" to JsonArray(emptyList()), "mood" to moodJson(json, lists),
        ),
    )

    private val json = Json { encodeDefaults = true; ignoreUnknownKeys = true }

    companion object {
        const val IMP = 1_790_000_000_000L
    }
}
