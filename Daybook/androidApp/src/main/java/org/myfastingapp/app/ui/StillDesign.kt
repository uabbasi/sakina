package org.myfastingapp.app.ui

import androidx.compose.material3.Text
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.runtime.remember
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.ImageShader
import androidx.compose.ui.graphics.ShaderBrush
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.res.imageResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.sp
import org.myfastingapp.app.R

/** Blue-grey "mist" neutrals with Braun orange as the only accent color. */
internal object Palette {
    val Background = Color(0xFFE8EEF1)
    val Surface = Color(0xFFF6F9FA)
    val Ink = Color(0xFF1F2A33)
    val Muted = Color(0xFF5B6873)
    val Rule = Color(0xFFC1CCD3)
    val Completed = Color(0xFFA7B6C0)
    val Pending = Color(0xFFD7DFE4)
    val Button = Color(0xFF2F4250)
    /** The orange for dots, lines and big shapes. Under 4.5:1 as small text (3.1:1 on the page, 3.7:1 under white). */
    val Accent = Color(0xFFE4572E)

    /** The orange for small text and for fills that carry white text: 4.7:1 on the page, 5.6:1 under white. */
    val AccentText = Color(0xFFB8401A)

    /** Every delete: white text on it is 6.4:1. */
    val Danger = Color(0xFFB3261E)
}

@OptIn(ExperimentalTextApi::class)
private fun hanken(weight: Int) = Font(
    R.font.hanken_grotesk,
    FontWeight(weight),
    variationSettings = FontVariation.Settings(FontVariation.weight(weight)),
)

// Hanken Grotesk has plain, undotted zeros; use "tnum" wherever digits tick.
internal val Hanken = FontFamily(hanken(300), hanken(400), hanken(500), hanken(600), hanken(700))

@OptIn(ExperimentalTextApi::class)
private val Gelasio = FontFamily(
    Font(R.font.gelasio, FontWeight.SemiBold, variationSettings = FontVariation.Settings(FontVariation.weight(600))),
)

internal fun stillTypography(): Typography {
    val base = Typography()
    return Typography(
        displayLarge = base.displayLarge.copy(fontFamily = Hanken),
        displayMedium = base.displayMedium.copy(fontFamily = Hanken),
        displaySmall = base.displaySmall.copy(fontFamily = Hanken),
        headlineLarge = base.headlineLarge.copy(fontFamily = Hanken),
        headlineMedium = base.headlineMedium.copy(fontFamily = Hanken),
        headlineSmall = base.headlineSmall.copy(fontFamily = Hanken),
        titleLarge = base.titleLarge.copy(fontFamily = Hanken),
        titleMedium = base.titleMedium.copy(fontFamily = Hanken),
        titleSmall = base.titleSmall.copy(fontFamily = Hanken),
        bodyLarge = base.bodyLarge.copy(fontFamily = Hanken),
        bodyMedium = base.bodyMedium.copy(fontFamily = Hanken),
        bodySmall = base.bodySmall.copy(fontFamily = Hanken),
        labelLarge = base.labelLarge.copy(fontFamily = Hanken),
        labelMedium = base.labelMedium.copy(fontFamily = Hanken),
        labelSmall = base.labelSmall.copy(fontFamily = Hanken),
    )
}

/** A barely visible paper texture over the background, so flat color reads as printed stock. */
@Composable
internal fun Modifier.paperGrain(): Modifier {
    val grain = ImageBitmap.imageResource(R.drawable.paper_grain)
    val brush = remember(grain) { ShaderBrush(ImageShader(grain, TileMode.Repeated, TileMode.Repeated)) }
    return drawBehind { drawRect(brush, alpha = 0.035f) }
}

@Composable
internal fun Wordmark(modifier: Modifier = Modifier) {
    val name = stringResource(R.string.app_name).lowercase()
    Text(
        text = buildAnnotatedString {
            append(name)
            withStyle(SpanStyle(color = Palette.Accent)) { append(".") }
        },
        modifier = modifier,
        fontFamily = Gelasio,
        fontWeight = FontWeight.SemiBold,
        fontSize = 30.sp,
        color = Palette.Ink,
    )
}
