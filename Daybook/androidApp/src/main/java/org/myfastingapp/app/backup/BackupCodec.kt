package org.myfastingapp.app.backup

import io.abbasi.daybook.mood.backup.MoodBackup
import io.abbasi.daybook.mood.backup.moodJson
import io.abbasi.daybook.mood.backup.moodSettingsJson
import io.abbasi.daybook.mood.backup.readMood
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightUnit
import java.time.DayOfWeek
import java.time.Instant

class BackupCodec(
    private val json: Json = Json {
        encodeDefaults = true
        ignoreUnknownKeys = true
    },
    /** Which app wrote a backup: "android", Build.MODEL and "1.2.0 (4)". Readers ignore them; they're for the backup owner. */
    private val platform: String? = null,
    private val device: String? = null,
    private val appVersion: String? = null,
) {
    fun encode(
        settings: UserSettings,
        sessions: List<FastSession>,
        weights: List<WeightEntry>,
        exportedAtEpochMillis: Long,
        mood: MoodBackup = MoodBackup(),
    ): String {
        val envelope = BackupEnvelope(
            exportedAtEpochMillis = exportedAtEpochMillis,
            appVersion = appVersion,
            platform = platform,
            device = device,
            settings = SettingsBackup(
                defaultPlanId = settings.defaultPlanId,
                customFastingMinutes = settings.customFastingMinutes,
                weightUnit = settings.weightUnit.storageValue,
                targetWeightKg = settings.targetWeightKg,
                fastStartMinute = settings.schedule.startMinuteOfDay,
                fastDays = settings.schedule.days.sorted().map { it.name },
                nudgeLastMeal = settings.schedule.lastMealNudge,
                nudgeBegin = settings.schedule.beginNudge,
                nudgeGoal = settings.schedule.goalNudge,
                scheduleSet = settings.schedule.isSet,
            ),
            sessions = sessions.sortedBy { it.startEpochMillis }.map { it.toBackup() },
            weights = weights.sortedBy { it.recordedEpochMillis }.map { it.toBackup() },
            mood = moodJson(json, mood.lists),
        )
        // Schema 4 (MOOD_SPEC §4.3): the mood keys go into `settings` after the fasting ones; compact, not pretty.
        val tree = json.encodeToJsonElement(BackupEnvelope.serializer(), envelope).jsonObject
        val settings = JsonObject(tree.getValue("settings").jsonObject + moodSettingsJson(json, mood.prefs))
        return json.encodeToString(JsonObject.serializer(), JsonObject(tree + ("settings" to settings)))
    }

    fun decode(rawJson: String): ImportedBackup {
        // Check the version before decoding: a newer schema may rename or retype fields this version needs.
        val tree = json.parseToJsonElement(rawJson).jsonObject
        val version = tree["schemaVersion"]?.jsonPrimitive?.intOrNull ?: CURRENT_SCHEMA_VERSION
        require(version <= CURRENT_SCHEMA_VERSION) {
            "This backup is from a newer Daybook. Update Daybook first."
        }
        val envelope = json.decodeFromString(BackupEnvelope.serializer(), rawJson)
        // A v4 app reads v3 files as having no mood data.
        require(envelope.schemaVersion in 3..CURRENT_SCHEMA_VERSION) {
            "Unsupported backup schema: ${envelope.schemaVersion}"
        }
        val settings = UserSettings(
            defaultPlanId = envelope.settings.defaultPlanId,
            customFastingMinutes = envelope.settings.customFastingMinutes.coerceIn(30, 7 * 24 * 60),
            weightUnit = WeightUnit.fromStorage(envelope.settings.weightUnit),
            targetWeightKg = envelope.settings.targetWeightKg?.coerceIn(20.0, 500.0),
            schedule = FastingSchedule(
                startMinuteOfDay = envelope.settings.fastStartMinute.coerceIn(0, 24 * 60 - 1),
                days = DayOfWeek.entries.filter { it.name in envelope.settings.fastDays }.toSet(),
                lastMealNudge = envelope.settings.nudgeLastMeal,
                beginNudge = envelope.settings.nudgeBegin,
                goalNudge = envelope.settings.nudgeGoal,
                isSet = envelope.settings.scheduleSet,
            ),
        )
        // One bad row shouldn't block a restore: skip rows that fail validation and count them.
        val sessions = envelope.sessions.mapNotNull { runCatching { it.validated() }.getOrNull() }
        val weights = envelope.weights.mapNotNull { runCatching { it.validated() }.getOrNull() }
        val skipped = envelope.sessions.size - sessions.size + envelope.weights.size - weights.size
        val mood = readMood(json, envelope.mood, tree["settings"])
        // Import replaces everything, so a backup whose every row is unreadable must not wipe the phone.
        require(skipped == 0 || sessions.isNotEmpty() || weights.isNotEmpty() || mood.lists.entries.isNotEmpty()) {
            "None of the entries in this backup could be read."
        }
        return ImportedBackup(settings, sessions, weights, skipped, mood)
    }

    fun encodeCsv(sessions: List<FastSession>): String {
        val header = listOf(
            "id",
            "plan_id",
            "plan_name",
            "target_seconds",
            "start_iso",
            "end_iso",
            "duration_seconds",
        ).joinToString(",")

        val rows = sessions
            .sortedBy { it.startEpochMillis }
            .map { session ->
                val end = session.endEpochMillis
                listOf(
                    session.id.toString(),
                    session.planId,
                    session.planName,
                    session.targetSeconds.toString(),
                    Instant.ofEpochMilli(session.startEpochMillis).toString(),
                    end?.let { Instant.ofEpochMilli(it).toString() }.orEmpty(),
                    end?.let { ((it - session.startEpochMillis) / 1_000L).coerceAtLeast(0L).toString() }.orEmpty(),
                ).joinToString(",") { it.csvEscape() }
            }
        return (listOf(header) + rows).joinToString("\n") + "\n"
    }

    private fun FastSession.toBackup(): SessionBackup = SessionBackup(
        planId = planId,
        planName = planName,
        targetSeconds = targetSeconds,
        startEpochMillis = startEpochMillis,
        endEpochMillis = endEpochMillis,
        createdEpochMillis = createdEpochMillis,
        updatedEpochMillis = updatedEpochMillis,
    )

    private fun WeightEntry.toBackup(): WeightBackup = WeightBackup(
        weightKg = weightKg,
        recordedEpochMillis = recordedEpochMillis,
        createdEpochMillis = createdEpochMillis,
    )

    private fun String.csvEscape(): String {
        val needsQuotes = any { it == ',' || it == '"' || it == '\n' || it == '\r' }
        if (!needsQuotes) return this
        return "\"" + replace("\"", "\"\"") + "\""
    }
}

data class ImportedBackup(
    val settings: UserSettings,
    val sessions: List<SessionBackup>,
    val weights: List<WeightBackup>,
    /** Rows that failed validation and were left out. */
    val skipped: Int = 0,
    /** The mood rows and settings (schema 4), with their own counts of what was left out. */
    val mood: MoodBackup = MoodBackup(),
)

@Serializable
data class BackupEnvelope(
    val schemaVersion: Int = CURRENT_SCHEMA_VERSION,
    val exportedAtEpochMillis: Long,
    val appVersion: String? = null,
    val platform: String? = null,
    val device: String? = null,
    val settings: SettingsBackup = SettingsBackup(),
    val sessions: List<SessionBackup> = emptyList(),
    val weights: List<WeightBackup> = emptyList(),
    /** The `mood` object (schema 4), read row by row by readMood so one bad row can't fail the file. */
    val mood: JsonElement? = null,
)

private const val CURRENT_SCHEMA_VERSION = 4

@Serializable
data class SettingsBackup(
    val defaultPlanId: String = FastPlans.DEFAULT_ID,
    val customFastingMinutes: Int = FastPlans.DEFAULT_CUSTOM_MINUTES,
    val weightUnit: String = WeightUnit.LB.storageValue,
    val targetWeightKg: Double? = null,
    // The fasting schedule; older backups have none, so they restore as not set.
    val fastStartMinute: Int = 20 * 60,
    val fastDays: List<String> = DayOfWeek.entries.map { it.name },
    val nudgeLastMeal: Boolean = true,
    val nudgeBegin: Boolean = true,
    val nudgeGoal: Boolean = true,
    val scheduleSet: Boolean = false,
)

@Serializable
data class SessionBackup(
    val planId: String,
    val planName: String,
    val targetSeconds: Long,
    val startEpochMillis: Long,
    val endEpochMillis: Long? = null,
    val createdEpochMillis: Long,
    val updatedEpochMillis: Long,
) {
    fun validated(): SessionBackup {
        require(planId.isNotBlank()) { "Session plan id is required." }
        require(planName.isNotBlank()) { "Session plan name is required." }
        require(targetSeconds in (30 * 60L)..FastPlans.MAX_TARGET_SECONDS) { "Invalid target duration." }
        require(startEpochMillis > 0L) { "Invalid start time." }
        endEpochMillis?.let { require(it > startEpochMillis) { "End time must be after start time." } }
        return this
    }
}

@Serializable
data class WeightBackup(
    val weightKg: Double,
    val recordedEpochMillis: Long,
    val createdEpochMillis: Long,
) {
    fun validated(): WeightBackup {
        require(weightKg in 20.0..500.0) { "Invalid weight." }
        require(recordedEpochMillis > 0L) { "Invalid weight date." }
        require(createdEpochMillis > 0L) { "Invalid weight created date." }
        return this
    }
}
