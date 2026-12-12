package org.myfastingapp.app.domain

import java.time.DayOfWeek
import java.time.LocalDate

data class UserSettings(
    val defaultPlanId: String = FastPlans.DEFAULT_ID,
    val customFastingMinutes: Int = FastPlans.DEFAULT_CUSTOM_MINUTES,
    val weightUnit: WeightUnit = WeightUnit.LB,
    val targetWeightKg: Double? = null,
    val schedule: FastingSchedule = FastingSchedule(),
    /** "Not tonight": the start date whose Last meal soon and Time to begin nudges are skipped. Not backed up. */
    val skipStartNudgesOn: LocalDate? = null,
) {
    val defaultPlan: FastPlan
        get() = FastPlans.resolve(defaultPlanId, customFastingMinutes)
}

enum class WeightUnit(val storageValue: String, val label: String) {
    LB("lb", "lb"),
    KG("kg", "kg");

    companion object {
        fun fromStorage(value: String?): WeightUnit {
            return entries.firstOrNull { it.storageValue == value } ?: LB
        }
    }
}

/** When you usually start fasting, and which gentle nudges you want around it. */
data class FastingSchedule(
    val startMinuteOfDay: Int = 20 * 60,
    val days: Set<DayOfWeek> = DayOfWeek.entries.toSet(),
    val lastMealNudge: Boolean = true,
    val beginNudge: Boolean = true,
    val goalNudge: Boolean = true,
    /** False until the schedule is first saved; Today asks for it until then. */
    val isSet: Boolean = false,
)
