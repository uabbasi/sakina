package io.abbasi.daybook.mood.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.modifiers.TextAutoSizeLayoutScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageShader
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.shared.resources.Res
import io.abbasi.daybook.shared.resources.hanken_grotesk
import io.abbasi.daybook.shared.resources.paper_grain
import org.jetbrains.compose.resources.Font
import org.jetbrains.compose.resources.imageResource

// Mood's visual language (MOOD_SPEC §3.14): Daybook's mist neutrals, the two mood palettes, Hanken Grotesk, the five
// faces drawn in code, and the squares that mean mood days. Circles mean fasts; squares mean mood.

/** Daybook's mist neutrals and Braun orange, the same values as the app's own. */
internal object Mist {
    val Background = Color(0xFFE8EEF1)
    val Surface = Color(0xFFF6F9FA)
    val Ink = Color(0xFF1F2A33)
    val Muted = Color(0xFF5B6873)
    val Rule = Color(0xFFC1CCD3)
    val Completed = Color(0xFFA7B6C0)
    val Pending = Color(0xFFD7DFE4)
    val Button = Color(0xFF2F4250)
    val Accent = Color(0xFFE4572E)

    /** Every delete: white text on it is 6.4:1. */
    val Danger = Color(0xFFB3261E)
}

/** The mood colors, level 5 (rad) first. Better days are lighter; the bad end is plum, well away from orange. */
val MIST_LEVELS: List<Color> = listOf(Color(0xFF5C8F8E), Color(0xFF4D7A74), Color(0xFF625B51), Color(0xFF5C3D54), Color(0xFF442945))
val SOFT_LEVELS: List<Color> = listOf(Color(0xFF489477), Color(0xFF4F7C54), Color(0xFF635C42), Color(0xFF5C3A65), Color(0xFF322D59))

/** A level's color (1–5) in [palette] ([MoodPrefs.MIST] or [MoodPrefs.SOFT]). */
fun moodColor(level: Int, palette: String): Color =
    (if (palette == MoodPrefs.SOFT) SOFT_LEVELS else MIST_LEVELS)[5 - level.coerceIn(1, 5)]

/** The text styles mood draws with: Hanken Grotesk, tabular figures, labels in 11 sp letter-spaced caps. */
@Immutable
internal class MoodType(val family: FontFamily) {
    val title = TextStyle(fontFamily = family, fontWeight = FontWeight.Light, fontSize = 36.sp, color = Mist.Ink)
    val label = TextStyle(fontFamily = family, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.4.sp, color = Mist.Muted)

    fun text(size: TextUnit, color: Color = Mist.Ink, weight: FontWeight = FontWeight.Normal) =
        TextStyle(fontFamily = family, fontSize = size, fontWeight = weight, color = color, fontFeatureSettings = "tnum")
}

private val LocalMoodType = staticCompositionLocalOf<MoodType?> { null }

@Composable
internal fun moodType(): MoodType {
    LocalMoodType.current?.let { return it }
    val weights = listOf(300, 400, 500, 600)
    val fonts = weights.map { w ->
        Font(Res.font.hanken_grotesk, FontWeight(w), variationSettings = FontVariation.Settings(FontVariation.weight(w)))
    }
    return remember(fonts) { MoodType(FontFamily(fonts)) }
}

/** A barely visible paper texture, as on every Daybook screen. */
@Composable
internal fun Modifier.paperGrain(): Modifier {
    val grain = imageResource(Res.drawable.paper_grain)
    val brush = remember(grain) { ShaderBrush(ImageShader(grain, TileMode.Repeated, TileMode.Repeated)) }
    return drawBehind { drawRect(brush, alpha = 0.035f) }
}

/**
 * One line (or [maxLines]) that shrinks to 60% before it truncates, so a slot never grows at font scale 1.3. With
 * [wholeWords], lines break only between words: a word too long for its line shrinks the text first (§3.2).
 */
@Composable
internal fun FitText(
    text: AnnotatedString,
    style: TextStyle,
    modifier: Modifier = Modifier,
    maxLines: Int = 1,
    minLines: Int = 1,
    wholeWords: Boolean = false,
) {
    BasicText(
        text = text,
        modifier = modifier,
        style = style,
        softWrap = maxLines > 1,
        maxLines = maxLines,
        minLines = minLines,
        overflow = TextOverflow.Ellipsis,
        autoSize = if (wholeWords) WholeWords(style.fontSize * 0.6f, style.fontSize) else TextAutoSize.StepBased(minFontSize = style.fontSize * 0.6f, maxFontSize = style.fontSize, stepSize = 0.5.sp),
    )
}

/** Half-sp steps down from [max], like [TextAutoSize.StepBased], until the text fits with no word split across lines. */
@Immutable
private data class WholeWords(val min: TextUnit, val max: TextUnit) : TextAutoSize {
    override fun TextAutoSizeLayoutScope.getFontSize(constraints: Constraints, text: AnnotatedString): TextUnit {
        var size = max.value
        while (size > min.value) {
            val layout = performLayout(constraints, text, size.sp)
            if (!layout.hasVisualOverflow && (0 until layout.lineCount - 1).none { splitsWord(text.text, layout.getLineEnd(it)) }) return size.sp
            size -= 0.5f
        }
        return min // the smallest size takes what it gets
    }
}

private fun splitsWord(text: String, lineEnd: Int) = lineEnd in 1 until text.length && !text[lineEnd - 1].isWhitespace() && !text[lineEnd].isWhitespace()

@Composable
internal fun FitText(text: String, style: TextStyle, modifier: Modifier = Modifier, maxLines: Int = 1, minLines: Int = 1, wholeWords: Boolean = false) =
    FitText(AnnotatedString(text), style, modifier, maxLines, minLines, wholeWords)

/** A text action with an orange plus: "+ ENTRY", "+ TITLE", "+ Add another". A disabled one (hidden) takes no taps. */
@Composable
internal fun QuietAction(label: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) {
    val type = moodType()
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(4.dp))
            .then(if (enabled) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 8.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicText("+", style = type.text(17.sp, Mist.Accent, FontWeight.SemiBold), modifier = Modifier.clearAndSetSemantics {})
        Spacer(Modifier.width(5.dp))
        BasicText(label.uppercase(), style = type.label.copy(color = Mist.Ink))
    }
}

/**
 * One of Daybook's five faces: a circle in the level's color with two eye dots and a mouth in white. Its shape
 * differs by level (open smile, smile, flat line, frown, deep frown), so it never relies on color alone.
 */
@Composable
fun MoodFace(level: Int, palette: String, size: Dp, modifier: Modifier = Modifier) {
    val color = moodColor(level, palette)
    Canvas(modifier.size(size)) { drawFace(level, color) }
}

internal fun DrawScope.drawFace(level: Int, color: Color) {
    val w = size.minDimension
    drawCircle(color)
    val white = Color.White
    val eyeY = w * 0.40f
    drawCircle(white, w * 0.068f, Offset(w * 0.34f, eyeY))
    drawCircle(white, w * 0.068f, Offset(w * 0.66f, eyeY))
    val stroke = Stroke(width = w * 0.075f, cap = StrokeCap.Round)
    fun curve(y0: Float, yControl: Float, x0: Float = 0.32f, x1: Float = 0.68f) = Path().apply {
        moveTo(w * x0, w * y0)
        quadraticTo(w * 0.5f, w * yControl, w * x1, w * y0)
    }
    when (level) {
        5 -> drawPath(
            Path().apply {
                moveTo(w * 0.29f, w * 0.58f)
                quadraticTo(w * 0.5f, w * 0.96f, w * 0.71f, w * 0.58f)
                close()
            },
            white,
        )
        4 -> drawPath(curve(0.60f, 0.78f), white, style = stroke)
        3 -> drawLine(white, Offset(w * 0.34f, w * 0.66f), Offset(w * 0.66f, w * 0.66f), stroke.width, StrokeCap.Round)
        2 -> drawPath(curve(0.72f, 0.58f), white, style = stroke)
        else -> drawPath(curve(0.76f, 0.46f, 0.30f, 0.70f), white, style = stroke)
    }
}

/**
 * A mood day's square, easing in over 700 ms when its day gets an entry. [fill] null draws only the [outline]
 * (width, color), or nothing at all; the square keeps its place either way.
 */
@Composable
fun MoodSquare(fill: Color?, size: Dp, modifier: Modifier = Modifier, outline: Pair<Dp, Color>? = null, corner: Dp = 2.dp) {
    val shape = RoundedCornerShape(corner)
    val color by animateColorAsState(fill ?: Color.Transparent, tween(700), label = "mood square")
    Box(
        modifier
            .size(size)
            .clip(shape)
            .background(color)
            .then(if (fill == null && outline != null) Modifier.border(outline.first, outline.second, shape) else Modifier),
    )
}

/** "YESTERDAY IS STILL OPEN · ADD IT", in the label style with ADD IT in ink, for Today's label slot (§3.5). */
internal fun yesterdayLine(): AnnotatedString = buildAnnotatedString {
    append("YESTERDAY IS STILL OPEN · ")
    withStyle(SpanStyle(color = Mist.Ink, fontWeight = FontWeight.SemiBold)) { append("ADD IT") }
}

// ---- small glyphs, drawn so shared needs no icon library ----

/** A small "▾"; [pointsRight] turns it to "›" (a collapsed group). */
@Composable
internal fun Chevron(size: Dp, color: Color, modifier: Modifier = Modifier, pointsRight: Boolean = false) {
    Canvas(modifier.size(size)) {
        val w = this.size.minDimension
        val stroke = w * 0.14f
        val (a, b, c) = if (pointsRight) {
            Triple(Offset(w * 0.35f, w * 0.2f), Offset(w * 0.68f, w * 0.5f), Offset(w * 0.35f, w * 0.8f))
        } else {
            Triple(Offset(w * 0.2f, w * 0.35f), Offset(w * 0.5f, w * 0.68f), Offset(w * 0.8f, w * 0.35f))
        }
        drawLine(color, a, b, stroke, StrokeCap.Round)
        drawLine(color, b, c, stroke, StrokeCap.Round)
    }
}

/** A five-pointed star, filled or outlined: a favorite. */
@Composable
internal fun Star(size: Dp, color: Color, filled: Boolean, modifier: Modifier = Modifier) {
    Canvas(modifier.size(size)) {
        val w = this.size.minDimension
        val c = Offset(w / 2, w * 0.53f)
        val path = Path()
        for (i in 0 until 10) {
            val r = if (i % 2 == 0) w * 0.5f else w * 0.21f
            val angle = kotlin.math.PI / 5 * i - kotlin.math.PI / 2
            val p = Offset(c.x + r * kotlin.math.cos(angle).toFloat(), c.y + r * kotlin.math.sin(angle).toFloat())
            if (i == 0) path.moveTo(p.x, p.y) else path.lineTo(p.x, p.y)
        }
        path.close()
        if (filled) drawPath(path, color) else drawPath(path, color, style = Stroke(width = w * 0.08f))
    }
}

/** "⋯": three dots. */
@Composable
internal fun MoreDots(size: Dp, color: Color, modifier: Modifier = Modifier) {
    Canvas(modifier.size(size)) {
        val w = this.size.minDimension
        for (x in listOf(0.2f, 0.5f, 0.8f)) drawCircle(color, w * 0.09f, Offset(w * x, w * 0.5f))
    }
}

// ---- dates, in English like the rest of Daybook (SPEC.md §2.9) ----

internal fun weekdayShort(date: kotlinx.datetime.LocalDate): String = date.dayOfWeek.name.take(3)

internal fun weekdayFull(date: kotlinx.datetime.LocalDate): String = date.dayOfWeek.name.lowercase().replaceFirstChar { it.uppercase() }

internal fun monthShort(date: kotlinx.datetime.LocalDate): String = date.month.name.take(3).lowercase().replaceFirstChar { it.uppercase() }

/** "Sep 23", with ", 2025" in another year than [today]'s. */
internal fun dayText(date: kotlinx.datetime.LocalDate, today: kotlinx.datetime.LocalDate): String =
    "${monthShort(date)} ${date.day}" + if (date.year != today.year) ", ${date.year}" else ""

/** "Today", "Yesterday", or "Tue, Sep 23". */
internal fun dayName(date: kotlinx.datetime.LocalDate, today: kotlinx.datetime.LocalDate): String =
    when (today.toEpochDays() - date.toEpochDays()) {
        0L -> "Today"
        1L -> "Yesterday"
        else -> "${weekdayFull(date).take(3)}, ${dayText(date, today)}"
    }
