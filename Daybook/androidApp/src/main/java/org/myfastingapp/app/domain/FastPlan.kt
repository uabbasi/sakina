package org.myfastingapp.app.domain

data class FastPlan(
    val id: String,
    val name: String,
    val fastingMinutes: Int,
    val eatingMinutes: Int? = null,
) {
    val label: String
        get() = eatingMinutes?.let { "$name (${fastingMinutes / 60}:${it / 60})" } ?: name
}

object FastPlans {
    const val CUSTOM_ID = "custom"
    const val DEFAULT_ID = "16_8"
    const val DEFAULT_CUSTOM_MINUTES = 16 * 60

    /** The longest target a fast can have. Backups reject anything longer (SessionBackup.validated). */
    const val MAX_TARGET_SECONDS = 7 * 24 * 60 * 60L

    val builtIns = listOf(
        FastPlan("13_11", "13:11", 13 * 60, 11 * 60),
        FastPlan(DEFAULT_ID, "16:8", 16 * 60, 8 * 60),
        FastPlan("18_6", "18:6", 18 * 60, 6 * 60),
        FastPlan("20_4", "20:4", 20 * 60, 4 * 60),
        FastPlan("omad", "OMAD", 23 * 60, 60),
        FastPlan("24h", "24h", 24 * 60),
    )

    fun builtInById(id: String): FastPlan? = builtIns.firstOrNull { it.id == id }

    fun resolve(id: String, customFastingMinutes: Int): FastPlan {
        return builtInById(id)
            ?: FastPlan(CUSTOM_ID, "Custom", customFastingMinutes.coerceIn(30, 7 * 24 * 60))
    }
}

/** A plan's name as shown. The stored name stays "OMAD" (it's in every fast and every backup); on screen it's words. */
fun displayPlanName(name: String): String = if (name == "OMAD") "One meal" else name
