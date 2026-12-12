package io.abbasi.daybook.mood.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf

/**
 * Mood's only haptics and its spoken line (MOOD_SPEC §3.14): a light click on a face, one soft haptic after a save,
 * and "Saved, good" for TalkBack. Selecting activities and scale boxes is silent. Each platform plays them with the
 * touch usage, so the phone's Touch feedback switch turns them off.
 */
interface MoodFeedback {
    fun faceClick()
    fun saved()
    fun announce(text: String)
}

/** Tests put a counting [MoodFeedback] here; otherwise the platform's own plays. */
val LocalMoodFeedback = staticCompositionLocalOf<MoodFeedback?> { null }

@Composable
internal fun moodFeedback(): MoodFeedback = LocalMoodFeedback.current ?: platformMoodFeedback()

@Composable
internal expect fun platformMoodFeedback(): MoodFeedback

/** While [enabled], Back calls [onBack] instead of closing the sheet it's in. */
@Composable
internal expect fun SheetBackHandler(enabled: Boolean, onBack: () -> Unit)
