package org.myfastingapp.app.domain

data class WeightEntry(
    val id: Long,
    val weightKg: Double,
    val recordedEpochMillis: Long,
    val createdEpochMillis: Long,
)

fun Double.kgToLb(): Double = this * 2.2046226218

fun Double.lbToKg(): Double = this / 2.2046226218

/** The weights Daybook accepts, in kilograms: a typo (a missing digit, a stone for a pound) is caught, not saved. */
const val MIN_WEIGHT_KG = 20.0
const val MAX_WEIGHT_KG = 500.0
