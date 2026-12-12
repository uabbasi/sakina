package org.myfastingapp.app

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.os.ParcelFileDescriptor
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.RemoteViews
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File

/**
 * Draws a widget's [RemoteViews] at an exact size in dp, on a wallpaper-grey background, to a PNG under the app's
 * external files directory (`adb pull /sdcard/Android/data/<app>/files/widgets`). Run at the phone's real display
 * density and font scale, it's how the widget is looked at without placing it on a launcher.
 */
object WidgetShots {
    fun shoot(name: String, widthDp: Int, heightDp: Int, views: RemoteViews) {
        val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
        val density = context.resources.displayMetrics.density
        val w = (widthDp * density).toInt()
        val h = (heightDp * density).toInt()
        val parent = FrameLayout(context)
        val root = views.apply(context, parent)
        parent.addView(root, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        parent.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY))
        parent.layout(0, 0, w, h)
        val pad = (12 * density).toInt()
        val bitmap = Bitmap.createBitmap(w + 2 * pad, h + 2 * pad, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(Color.rgb(112, 128, 144))
        canvas.translate(pad.toFloat(), pad.toFloat())
        parent.draw(canvas)
        val dir = File(context.getExternalFilesDir(null), "widgets").apply { mkdirs() }
        val file = File(dir, "$name.png")
        file.outputStream().use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        // The connected run uninstalls the app and its files, so the shell copies each one out to /data/local/tmp.
        val ui = InstrumentationRegistry.getInstrumentation().uiAutomation
        // Reading the output to its end is what waits for the command to finish.
        ParcelFileDescriptor.AutoCloseInputStream(ui.executeShellCommand("mkdir -p $OUT")).use { it.readBytes() }
        ParcelFileDescriptor.AutoCloseInputStream(ui.executeShellCommand("cp ${file.absolutePath} $OUT/$name.png")).use { it.readBytes() }
    }

    /** `adb pull /data/local/tmp/widget-shots`. */
    private const val OUT = "/data/local/tmp/widget-shots"
}
