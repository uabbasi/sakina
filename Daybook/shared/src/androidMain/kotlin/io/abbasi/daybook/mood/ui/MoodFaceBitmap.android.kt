package io.abbasi.daybook.mood.ui

import android.graphics.Bitmap
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection

/** One of the five faces as a [sizePx] square bitmap, drawn by the same code as the app's, for the home-screen widget. */
fun moodFaceBitmap(level: Int, palette: String, sizePx: Int): Bitmap {
    val image = ImageBitmap(sizePx, sizePx)
    CanvasDrawScope().draw(Density(1f), LayoutDirection.Ltr, Canvas(image), Size(sizePx.toFloat(), sizePx.toFloat())) {
        drawFace(level, moodColor(level, palette))
    }
    return image.asAndroidBitmap()
}
