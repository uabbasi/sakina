package io.abbasi.daybook.mood.ui

import android.content.Context
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.VibratorManager
import android.view.View
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalView

@Composable
internal actual fun platformMoodFeedback(): MoodFeedback {
    val context = LocalContext.current
    val view = LocalView.current
    val haptics = LocalHapticFeedback.current
    return remember(context, view, haptics) { AndroidMoodFeedback(context, view, haptics) }
}

/**
 * VibrationEffect primitives where the phone has them (the Pixel), the view's haptics otherwise.
 * ponytail: the strengths are a first guess; tune them on the Pixel.
 */
private class AndroidMoodFeedback(context: Context, private val view: View, private val fallback: HapticFeedback) : MoodFeedback {
    private val vibrator = context.getSystemService(VibratorManager::class.java)?.defaultVibrator

    override fun faceClick() = play(VibrationEffect.Composition.PRIMITIVE_CLICK, 0.5f, HapticFeedbackType.ContextClick)

    override fun saved() = play(VibrationEffect.Composition.PRIMITIVE_TICK, 0.7f, HapticFeedbackType.Confirm)

    @Suppress("DEPRECATION") // nothing on screen says it; it's for TalkBack only
    override fun announce(text: String) = view.announceForAccessibility(text)

    private fun play(primitive: Int, scale: Float, type: HapticFeedbackType) {
        val v = vibrator
        if (v != null && v.areAllPrimitivesSupported(primitive)) {
            val effect = VibrationEffect.startComposition().addPrimitive(primitive, scale).compose()
            v.vibrate(effect, VibrationAttributes.createForUsage(VibrationAttributes.USAGE_TOUCH))
        } else {
            fallback.performHapticFeedback(type)
        }
    }
}

// The platform's own back dispatch (API 33 and up; Daybook's minimum is 36), above the sheet's dialog.
@Composable
internal actual fun SheetBackHandler(enabled: Boolean, onBack: () -> Unit) {
    val view = LocalView.current
    val current = rememberUpdatedState(onBack)
    DisposableEffect(view, enabled) {
        val dispatcher = if (enabled) view.findOnBackInvokedDispatcher() else null
        val callback = OnBackInvokedCallback { current.value() }
        dispatcher?.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_OVERLAY, callback)
        onDispose { dispatcher?.unregisterOnBackInvokedCallback(callback) }
    }
}
