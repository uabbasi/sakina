package io.abbasi.daybook.mood.ui

import androidx.compose.ui.graphics.Color
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.Scale
import kotlin.math.cbrt
import kotlin.math.pow
import kotlin.math.sqrt
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * The three checks every mood palette passes (MOOD_SPEC §3.14), with their numbers printed, and the small formats
 * the screens show.
 */
class MoodLookTest {
    private val background = Color(0xFFE8EEF1)
    private val neighbors = mapOf(
        "Braun orange" to Color(0xFFE4572E),
        "button slate" to Color(0xFF2F4250),
        "Completed" to Color(0xFFA7B6C0),
        "Pending" to Color(0xFFD7DFE4),
    )

    @Test
    fun bothPalettesPassTheThreeChecks() {
        for ((name, palette) in listOf(MoodPrefs.MIST to MIST_LEVELS, MoodPrefs.SOFT to SOFT_LEVELS)) {
            println("$name palette, level 5 (rad) to 1 (awful):")
            palette.forEachIndexed { i, color ->
                val onBackground = contrast(color, background)
                val white = contrast(Color.White, color)
                val distances = neighbors.mapValues { (_, other) -> deltaE(color, other) }
                println(
                    "  ${5 - i}: contrast ${fmt(onBackground)}:1 on the background, white features ${fmt(white)}:1, " +
                        distances.entries.joinToString { (n, d) -> "ΔE ${fmt(d)} from $n" } + ", L* ${fmt(lab(color)[0])}",
                )
                // 1. The 8–10 dp squares read as filled: 3:1 against the background; white features at 3.6:1 or more.
                assertTrue(onBackground >= 3.0, "$name level ${5 - i} on the background: $onBackground")
                assertTrue(white >= 3.6, "$name level ${5 - i} under white: $white")
                // 2. Clearly apart from orange, slate, Completed and Pending (CIELAB ΔE of at least 20).
                distances.forEach { (n, d) -> assertTrue(d >= 20.0, "$name level ${5 - i} is $d from $n") }
            }
            // 3. In grayscale the five stay apart: lightness steps of about 9 L* between neighbors, lighter for better.
            val steps = palette.zipWithNext { a, b -> lab(a)[0] - lab(b)[0] }
            println("  L* steps: ${steps.joinToString { fmt(it) }}")
            steps.forEach { assertTrue(it in 7.5..10.5, "$name lightness step $it") }
        }
    }

    @Test
    fun moodColorMapsLevelsToThePalette() {
        assertEquals(Color(0xFF5C8F8E), moodColor(5, MoodPrefs.MIST))
        assertEquals(Color(0xFF442945), moodColor(1, MoodPrefs.MIST))
        assertEquals(Color(0xFF322D59), moodColor(1, MoodPrefs.SOFT))
        assertEquals(moodColor(1, MoodPrefs.MIST), moodColor(0, MoodPrefs.MIST))
    }

    @Test
    fun valueTexts() {
        val energy = Scale(uid = "e", name = "Energy", type = Scale.TEXT, steps = listOf("Drained", "Low", "OK", "Good", "Full"))
        val stress = Scale(uid = "s", name = "Stress", type = Scale.NUMBER, min = 1, max = 10, unit = "points")
        val sleep = Scale(uid = "t", name = "Sleep", type = Scale.TIME)
        assertEquals("OK · 3 of 5", scaleValueText(energy, 3))
        assertEquals("5 of 10 points", scaleValueText(stress, 5))
        assertEquals("1h 30m", scaleValueText(sleep, 90))
        assertEquals("—", scaleValueText(energy, null))
        assertEquals("45m", minutesText(45))
        assertEquals("2h", minutesText(120))
    }

    private fun fmt(x: Double) = ((x * 10).toLong() / 10.0).toString()

    private fun linear(c: Float): Double = if (c <= 0.04045f) c / 12.92 else ((c + 0.055) / 1.055).pow(2.4)

    private fun luminance(c: Color) = 0.2126 * linear(c.red) + 0.7152 * linear(c.green) + 0.0722 * linear(c.blue)

    private fun contrast(a: Color, b: Color): Double {
        val (hi, lo) = listOf(luminance(a), luminance(b)).sortedDescending()
        return (hi + 0.05) / (lo + 0.05)
    }

    /** CIELAB (D65) from sRGB. */
    private fun lab(c: Color): DoubleArray {
        val r = linear(c.red)
        val g = linear(c.green)
        val b = linear(c.blue)
        val x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047
        val y = 0.2126 * r + 0.7152 * g + 0.0722 * b
        val z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883
        fun f(t: Double) = if (t > 216.0 / 24389) cbrt(t) else (24389.0 / 27 * t + 16) / 116
        return doubleArrayOf(116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z)))
    }

    private fun deltaE(a: Color, b: Color): Double {
        val p = lab(a)
        val q = lab(b)
        return sqrt((p[0] - q[0]).pow(2) + (p[1] - q[1]).pow(2) + (p[2] - q[2]).pow(2))
    }
}
