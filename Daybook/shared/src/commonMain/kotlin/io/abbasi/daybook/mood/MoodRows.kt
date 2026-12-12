package io.abbasi.daybook.mood

import androidx.room.ColumnInfo
import androidx.room.Entity
import androidx.room.Index
import androidx.room.PrimaryKey
import androidx.room.TypeConverter
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

// The six mood tables of schema v4 (MOOD_SPEC §4.1–4.2). Each row class is also the row of backup JSON v4 (§4.3),
// so property names are the JSON keys. `order` is stored as `sortOrder`, because ORDER is an SQL keyword.
// Strings stand in for the spec's small enums; the constants below are the only values written.

@Serializable
@Entity(tableName = "moods")
data class Mood(
    @PrimaryKey val uid: String,
    val level: Int,
    val name: String,
    /** [FACE] for the level's own face, or one emoji. */
    val icon: String = FACE,
    val isDefault: Boolean = false,
    val archived: Boolean = false,
    @ColumnInfo(name = "sortOrder") val order: Int = 0,
    val createdEpochMillis: Long = 0,
    val updatedEpochMillis: Long = 0,
) {
    companion object {
        const val FACE = "face"
    }
}

@Serializable
@Entity(tableName = "activity_groups")
data class ActivityGroup(
    @PrimaryKey val uid: String,
    val name: String,
    @ColumnInfo(name = "sortOrder") val order: Int = 0,
    val expanded: Boolean = true,
    val archived: Boolean = false,
    val createdEpochMillis: Long = 0,
    val updatedEpochMillis: Long = 0,
)

@Serializable
@Entity(tableName = "activities")
data class Activity(
    @PrimaryKey val uid: String,
    val name: String,
    val groupUid: String,
    /** An icon key (a Material Symbols name, see [activityIcon]), or empty for a monogram. */
    val icon: String = "",
    @ColumnInfo(name = "sortOrder") val order: Int = 0,
    val archived: Boolean = false,
    val createdEpochMillis: Long = 0,
    val updatedEpochMillis: Long = 0,
)

@Serializable
@Entity(tableName = "scales")
data class Scale(
    @PrimaryKey val uid: String,
    val name: String,
    /** [NUMBER], [TEXT] or [TIME]. */
    val type: String,
    /** Number scales only. */
    val min: Int? = null,
    val max: Int? = null,
    val unit: String? = null,
    /** Text scales only: 3–10 labels; a value N means steps[N - 1]. */
    val steps: List<String> = emptyList(),
    /** [AVERAGE] or [SUM]. */
    val metric: String = AVERAGE,
    val higherIsBetter: Boolean = true,
    val icon: String = "",
    @ColumnInfo(name = "sortOrder") val order: Int = 0,
    val archived: Boolean = false,
    val createdEpochMillis: Long = 0,
    val updatedEpochMillis: Long = 0,
) {
    /** The whole numbers this scale accepts. */
    val range: IntRange
        get() = when (type) {
            NUMBER -> (min ?: 1)..(max ?: 10)
            TEXT -> 1..steps.size
            else -> 0..MAX_TIME_MINUTES
        }

    companion object {
        const val NUMBER = "number"
        const val TEXT = "text"
        const val TIME = "time"
        const val AVERAGE = "average"
        const val SUM = "sum"
        const val MAX_TIME_MINUTES = 1440
    }
}

@Serializable
@Entity(tableName = "goals")
data class Goal(
    @PrimaryKey val uid: String,
    val activityUid: String,
    /** Empty means the activity's name shows. */
    val name: String = "",
    /** [DAILY], [WEEKLY] or [MONTHLY]. */
    val repeat: String,
    /** Daily goals: "MONDAY" … "SUNDAY". */
    val weekdays: List<String> = emptyList(),
    /** Weekly 1–6, monthly 1–31. */
    val times: Int = 1,
    val startDate: String,
    val endDate: String? = null,
    val note: String = "",
    val archived: Boolean = false,
    @ColumnInfo(name = "sortOrder") val order: Int = 0,
    val createdEpochMillis: Long = 0,
    val updatedEpochMillis: Long = 0,
) {
    companion object {
        const val DAILY = "daily"
        const val WEEKLY = "weekly"
        const val MONTHLY = "monthly"
    }
}

@Serializable
@Entity(tableName = "mood_entries", indices = [Index("date")])
data class MoodEntry(
    @PrimaryKey val uid: String,
    /** The local date, YYYY-MM-DD, with no zone. */
    val date: String,
    val minuteOfDay: Int,
    val moodUid: String,
    /** Distinct; stored as one space-separated TEXT column. Shown in group, then activity, order. */
    val activityUids: Set<String> = emptySet(),
    /** Scale uid to a whole number in that scale's [Scale.range]; stored as a JSON object. */
    val scaleValues: Map<String, Int> = emptyMap(),
    val noteTitle: String = "",
    /** The note in the HTML subset (see NoteHtml.kt); bytes from Daylio are kept until the note is edited. */
    val noteHtml: String = "",
    val favorite: Boolean = false,
    /** [DAYBOOK] or [DAYLIO]. */
    val source: String = DAYBOOK,
    /** Set only for daylio rows. */
    val importedEpochMillis: Long? = null,
    val createdEpochMillis: Long = 0,
    val updatedEpochMillis: Long = 0,
) {
    companion object {
        const val DAYBOOK = "daybook"
        const val DAYLIO = "daylio"
    }
}

/** Room converters for the mood rows. MyFastingAppDatabase lists this class in its @TypeConverters. */
class MoodConverters {
    @TypeConverter fun uidsToText(uids: Set<String>): String = uids.joinToString(" ")
    @TypeConverter fun textToUids(text: String): Set<String> = text.split(' ').filterTo(LinkedHashSet()) { it.isNotEmpty() }
    @TypeConverter fun valuesToText(values: Map<String, Int>): String = Json.encodeToString(values)
    @TypeConverter fun textToValues(text: String): Map<String, Int> = Json.decodeFromString(text)
    @TypeConverter fun listToText(list: List<String>): String = Json.encodeToString(list)
    @TypeConverter fun textToList(text: String): List<String> = Json.decodeFromString(text)
}
