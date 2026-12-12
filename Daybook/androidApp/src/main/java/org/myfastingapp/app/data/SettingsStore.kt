package org.myfastingapp.app.data

import android.content.Context
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.doublePreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.longPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.UserSettings
import org.myfastingapp.app.domain.WeightUnit
import java.time.DayOfWeek
import java.time.LocalDate

internal val Context.myFastingAppSettings by preferencesDataStore("myfastingapp_settings")

class SettingsStore(private val context: Context) {
    val settings: Flow<UserSettings> = context.myFastingAppSettings.data.map { preferences ->
        UserSettings(
            defaultPlanId = preferences[Keys.DEFAULT_PLAN_ID] ?: FastPlans.DEFAULT_ID,
            customFastingMinutes = preferences[Keys.CUSTOM_FASTING_MINUTES] ?: FastPlans.DEFAULT_CUSTOM_MINUTES,
            weightUnit = WeightUnit.fromStorage(preferences[Keys.WEIGHT_UNIT]),
            targetWeightKg = preferences[Keys.TARGET_WEIGHT_KG],
            schedule = FastingSchedule().let { default ->
                FastingSchedule(
                    startMinuteOfDay = preferences[Keys.FAST_START_MINUTE]?.coerceIn(0, LAST_MINUTE) ?: default.startMinuteOfDay,
                    days = preferences[Keys.FAST_DAYS]?.let { stored -> DayOfWeek.entries.filter { it.name in stored }.toSet() } ?: default.days,
                    lastMealNudge = preferences[Keys.NUDGE_LAST_MEAL] ?: default.lastMealNudge,
                    beginNudge = preferences[Keys.NUDGE_BEGIN] ?: default.beginNudge,
                    goalNudge = preferences[Keys.NUDGE_GOAL] ?: default.goalNudge,
                    isSet = preferences[Keys.SCHEDULE_SET] ?: default.isSet,
                )
            },
            skipStartNudgesOn = preferences[Keys.SKIP_START_NUDGES_ON]?.let(LocalDate::ofEpochDay),
        )
    }

    suspend fun setDefaultPlan(planId: String) {
        context.myFastingAppSettings.edit { it[Keys.DEFAULT_PLAN_ID] = planId }
    }

    suspend fun setCustomFastingMinutes(minutes: Int) {
        context.myFastingAppSettings.edit {
            it[Keys.DEFAULT_PLAN_ID] = FastPlans.CUSTOM_ID
            it[Keys.CUSTOM_FASTING_MINUTES] = minutes.coerceIn(30, 7 * 24 * 60)
        }
    }

    /** Only picking a start time (or saving the sheet) marks it set; a switch flipped before that just remembers the switch. */
    suspend fun setSchedule(schedule: FastingSchedule) {
        context.myFastingAppSettings.edit { it.putSchedule(schedule) }
    }

    suspend fun setSkipStartNudgesOn(date: LocalDate) {
        context.myFastingAppSettings.edit { it[Keys.SKIP_START_NUDGES_ON] = date.toEpochDay() }
    }

    suspend fun setWeightUnit(unit: WeightUnit) {
        context.myFastingAppSettings.edit {
            it[Keys.WEIGHT_UNIT] = unit.storageValue
        }
    }

    suspend fun setTargetWeightKg(weightKg: Double?) {
        context.myFastingAppSettings.edit {
            if (weightKg == null) {
                it.remove(Keys.TARGET_WEIGHT_KG)
            } else {
                it[Keys.TARGET_WEIGHT_KG] = weightKg.coerceIn(20.0, 500.0)
            }
        }
    }

    suspend fun replace(settings: UserSettings) {
        context.myFastingAppSettings.edit {
            it[Keys.DEFAULT_PLAN_ID] = settings.defaultPlanId
            it[Keys.CUSTOM_FASTING_MINUTES] = settings.customFastingMinutes.coerceIn(30, 7 * 24 * 60)
            it.putSchedule(settings.schedule)
            it[Keys.WEIGHT_UNIT] = settings.weightUnit.storageValue
            if (settings.targetWeightKg == null) {
                it.remove(Keys.TARGET_WEIGHT_KG)
            } else {
                it[Keys.TARGET_WEIGHT_KG] = settings.targetWeightKg.coerceIn(20.0, 500.0)
            }
        }
    }

    suspend fun reset() {
        context.myFastingAppSettings.edit { it.clear() }
    }

    private fun MutablePreferences.putSchedule(schedule: FastingSchedule) {
        this[Keys.FAST_START_MINUTE] = schedule.startMinuteOfDay.coerceIn(0, LAST_MINUTE)
        this[Keys.FAST_DAYS] = schedule.days.map { it.name }.toSet()
        this[Keys.NUDGE_LAST_MEAL] = schedule.lastMealNudge
        this[Keys.NUDGE_BEGIN] = schedule.beginNudge
        this[Keys.NUDGE_GOAL] = schedule.goalNudge
        this[Keys.SCHEDULE_SET] = schedule.isSet
    }

    private object Keys {
        val DEFAULT_PLAN_ID = stringPreferencesKey("default_plan_id")
        val CUSTOM_FASTING_MINUTES = intPreferencesKey("custom_fasting_minutes")
        val WEIGHT_UNIT = stringPreferencesKey("weight_unit")
        val TARGET_WEIGHT_KG = doublePreferencesKey("target_weight_kg")
        val FAST_START_MINUTE = intPreferencesKey("fast_start_minute")
        val FAST_DAYS = stringSetPreferencesKey("fast_days")
        val NUDGE_LAST_MEAL = booleanPreferencesKey("nudge_last_meal")
        val NUDGE_BEGIN = booleanPreferencesKey("nudge_begin")
        val NUDGE_GOAL = booleanPreferencesKey("nudge_goal")
        val SCHEDULE_SET = booleanPreferencesKey("schedule_set")
        val SKIP_START_NUDGES_ON = longPreferencesKey("skip_start_nudges_on")
    }
}

private const val LAST_MINUTE = 24 * 60 - 1
