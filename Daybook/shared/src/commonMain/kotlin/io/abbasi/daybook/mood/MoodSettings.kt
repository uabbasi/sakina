package io.abbasi.daybook.mood

import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map

/** Mood's settings (MOOD_SPEC §4.1), all backed up. The check-in keys are left out with the check-in (decision 7). */
data class MoodPrefs(
    val enabled: Boolean = false,
    /** [MIST] or [SOFT]. */
    val palette: String = MIST,
    val showGroups: Boolean = true,
    /** [SORT_YOURS], [SORT_AZ] or [SORT_COUNT]. */
    val activitySort: String = SORT_YOURS,
    /** The Daylio export last brought in, YYYY-MM-DD, or empty. */
    val daylioExportDate: String = "",
    val daylioImportedAt: Long? = null,
    /** Goals left off Today's goals line, by uid; any other goal shows there, so a new one does. */
    val hiddenGoals: Set<String> = emptySet(),
) {
    companion object {
        const val MIST = "mist"
        const val SOFT = "soft"
        const val SORT_YOURS = "yours"
        const val SORT_AZ = "az"
        const val SORT_COUNT = "count"
    }
}

/**
 * Mood's keys in the app's one settings DataStore (`myfastingapp_settings`), beside the fasting keys. Pass the same
 * DataStore instance the fasting SettingsStore uses: one file may have only one DataStore in a process.
 */
class MoodSettings(private val store: DataStore<Preferences>) {
    val prefs: Flow<MoodPrefs> = store.data.map { p ->
        MoodPrefs(
            enabled = p[ENABLED] ?: false,
            palette = p[PALETTE] ?: MoodPrefs.MIST,
            showGroups = p[SHOW_GROUPS] ?: true,
            activitySort = p[ACTIVITY_SORT] ?: MoodPrefs.SORT_YOURS,
            daylioExportDate = p[DAYLIO_EXPORT_DATE].orEmpty(),
            daylioImportedAt = p[DAYLIO_IMPORTED_AT],
            hiddenGoals = p[HIDDEN_GOALS].orEmpty(),
        )
    }

    suspend fun setEnabled(on: Boolean) { store.edit { it[ENABLED] = on } }
    suspend fun setPalette(palette: String) { store.edit { it[PALETTE] = palette } }
    suspend fun setShowGroups(on: Boolean) { store.edit { it[SHOW_GROUPS] = on } }
    suspend fun setActivitySort(sort: String) { store.edit { it[ACTIVITY_SORT] = sort } }
    suspend fun setGoalOnToday(uid: String, on: Boolean) {
        store.edit { val hidden = it[HIDDEN_GOALS].orEmpty(); it[HIDDEN_GOALS] = if (on) hidden - uid else hidden + uid }
    }

    /** Import, Bring back: write every mood key at once; a missing value is removed, not written empty. */
    suspend fun replace(prefs: MoodPrefs) {
        store.edit {
            it[ENABLED] = prefs.enabled
            it[PALETTE] = prefs.palette
            it[SHOW_GROUPS] = prefs.showGroups
            it[ACTIVITY_SORT] = prefs.activitySort
            if (prefs.daylioExportDate.isEmpty()) it.remove(DAYLIO_EXPORT_DATE) else it[DAYLIO_EXPORT_DATE] = prefs.daylioExportDate
            if (prefs.daylioImportedAt == null) it.remove(DAYLIO_IMPORTED_AT) else it[DAYLIO_IMPORTED_AT] = prefs.daylioImportedAt
            if (prefs.hiddenGoals.isEmpty()) it.remove(HIDDEN_GOALS) else it[HIDDEN_GOALS] = prefs.hiddenGoals
        }
    }

    companion object {
        val ENABLED = booleanPreferencesKey("mood_enabled")
        val PALETTE = stringPreferencesKey("mood_palette")
        val SHOW_GROUPS = booleanPreferencesKey("mood_show_groups")
        val ACTIVITY_SORT = stringPreferencesKey("mood_activity_sort")
        val DAYLIO_EXPORT_DATE = stringPreferencesKey("mood_daylio_export_date")
        val DAYLIO_IMPORTED_AT = longPreferencesKey("mood_daylio_imported_at")
        val HIDDEN_GOALS = stringSetPreferencesKey("mood_goals_hidden")
    }
}
