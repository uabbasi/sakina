package org.myfastingapp.app.ui

import org.myfastingapp.app.domain.displayPlanName
import android.annotation.SuppressLint
import android.content.Context
import android.os.SystemClock
import android.os.VibrationAttributes
import android.os.VibrationEffect
import android.os.VibrationEffect.Composition.PRIMITIVE_CLICK
import android.os.VibrationEffect.Composition.PRIMITIVE_LOW_TICK
import android.os.VibrationEffect.Composition.PRIMITIVE_SLOW_RISE
import android.os.VibrationEffect.Composition.PRIMITIVE_TICK
import android.os.Vibrator
import android.os.VibratorManager
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.hapticfeedback.HapticFeedback
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameMillis
import androidx.compose.material3.LocalTextStyle
import kotlinx.coroutines.launch
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.togetherWith
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.fadeOut
import androidx.compose.animation.fadeIn
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.shrinkVertically
import androidx.compose.runtime.derivedStateOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.animation.core.tween
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.ui.MoodSheets
import io.abbasi.daybook.mood.ui.WeekMoodSquare
import io.abbasi.daybook.mood.ui.YesterdayOpenLine
import io.abbasi.daybook.mood.ui.moodWord
import io.abbasi.daybook.mood.ui.showDay
import io.abbasi.daybook.mood.ui.showYesterday
import kotlinx.coroutines.delay
import kotlinx.datetime.toKotlinLocalDate
import kotlin.math.roundToInt
import org.myfastingapp.app.R
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.MIN_SAVED_FAST_MILLIS
import org.myfastingapp.app.domain.PhaseBox
import org.myfastingapp.app.domain.spoken
import org.myfastingapp.app.domain.indexForElapsed
import org.myfastingapp.app.domain.fastPhases
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightUnit
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

private val clockFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("h:mm a")
internal val labelStyle = TextStyle(fontFamily = Hanken, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.4.sp, color = Palette.Muted)
internal val valueStyle = TextStyle(fontFamily = Hanken, fontSize = 20.sp, fontFeatureSettings = "tnum", color = Palette.Ink)

@Composable
internal fun TodayScreen(
    uiState: MyFastingAppUiState,
    viewModel: MyFastingAppViewModel,
    /** "Not backed up since Oct 12…", when a change more than a day old isn't on the home server. */
    backupNote: String?,
    onOpenSettings: () -> Unit,
    onFastEnded: (message: String, undo: () -> Unit) -> Unit,
    /** Mood's week squares and yesterday line, when mood is on (MOOD_SPEC §3.5); null leaves Today as it was. */
    mood: MoodState? = null,
    moodSheets: MoodSheets? = null,
) {
    val session = uiState.activeSession
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    var editing by remember { mutableStateOf<FastSession?>(null) }
    var choosingPlan by remember { mutableStateOf(false) }
    var settingSchedule by remember { mutableStateOf(false) }
    val lifecycleOwner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val view = LocalView.current
    val beats = rememberBeats()
    // The start moment and hold to end. Every initial value is the settled look, so a relaunch, a tab return
    // or a fast started from the widget or a notification shows no moment and plays no haptic.
    val halo = remember { Animatable(0f) }
    val sweep = remember { Animatable(1f) }
    val lift = remember { Animatable(0f) }
    val fill = remember { Animatable(0f) }
    val hintAlpha = remember { Animatable(0f) }
    var startTapAt by remember { mutableLongStateOf(0L) }
    var begun by remember { mutableStateOf(false) }
    var summary by remember { mutableStateOf<EndSummary?>(null) }
    var hintKey by remember { mutableIntStateOf(0) }
    var askToEnd by remember { mutableStateOf(false) }
    var showingGoals by remember { mutableStateOf(false) }

    // Minute precision is all the screen shows, but tick each second so the minute flips on time.
    LaunchedEffect(session?.id, lifecycleOwner) {
        now = System.currentTimeMillis()
        if (session != null) {
            lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
                while (true) {
                    now = System.currentTimeMillis()
                    delay(1_000L)
                }
            }
        }
    }

    val plan = uiState.selectedPlan
    val targetMillis = (session?.displayTargetSeconds() ?: plan.fastingMinutes * 60L) * 1_000L
    val elapsed = session?.durationMillis(now) ?: 0L
    val progress = if (session == null) 0f else (elapsed.toFloat() / targetMillis).coerceIn(0f, 1f)
    val planLabel = displayPlanName(session?.planName ?: plan.name)
    val stats = TodayStats(
        started = session?.let { clock(it.startEpochMillis) },
        ends = session?.let { clock(it.startEpochMillis + targetMillis) },
        weights = uiState.weights,
        unit = uiState.settings.weightUnit,
        sessions = uiState.sessions,
        now = now,
        onEditTimes = { session?.let { editing = it } },
    )

    fun start() {
        val tapAt = SystemClock.uptimeMillis()
        if (tapAt - startTapAt < MOMENT_WINDOW_MILLIS) return // one start per tap, even if the database is slow
        startTapAt = tapAt
        beats.begin()
        summary = null
        scope.launch { sweep.snapTo(0f) }
        scope.launch {
            halo.animateTo(1f, tween(450, easing = FastOutSlowInEasing))
            halo.animateTo(0f, tween(750, easing = LinearOutSlowInEasing))
        }
        viewModel.startFast(plan)
    }

    // The rest of the moment waits for the fast to exist, and plays only right after a START tap.
    LaunchedEffect(session?.id) {
        if (session != null) summary = null // Undo keeps the summary up until the fast is back
        begun = session != null && SystemClock.uptimeMillis() - startTapAt <= MOMENT_WINDOW_MILLIS
        if (!begun) {
            sweep.snapTo(1f)
            return@LaunchedEffect
        }
        launch { sweep.animateTo(1f, tween(520, delayMillis = 250, easing = FastOutSlowInEasing)) }
        launch {
            lift.animateTo(0.3f, tween(400, delayMillis = 100, easing = FastOutSlowInEasing))
            lift.animateTo(0f, tween(700, easing = LinearOutSlowInEasing))
        }
        delay(4_000L) // content, not motion: it stays this long even with animations off
        begun = false
    }

    fun finish(active: FastSession) {
        val endedAt = System.currentTimeMillis()
        val ended = endSummary(active.durationMillis(endedAt), active.displayTargetSeconds() * 1_000L)
        beats.settle()
        summary = ended
        scope.launch {
            lift.snapTo(progress)
            lift.animateTo(0f, tween(1_200, easing = LinearOutSlowInEasing))
        }
        // Straight back to ink: fading orange over it would pass through brown.
        scope.launch { fill.snapTo(0f) }
        viewModel.endFast(endedAt)
        onFastEnded(if (ended.saved) "Fast saved" else "Fast stopped") {
            viewModel.resumeFast(active.id)
            // Deprecated for live regions, but nothing on screen says this; it's for TalkBack only.
            @Suppress("DEPRECATION")
            view.announceForAccessibility("Fast resumed")
        }
    }
    LaunchedEffect(summary) {
        if (summary != null) {
            delay(5_000L)
            summary = null
        }
    }
    LaunchedEffect(hintKey) {
        if (hintKey > 0) {
            hintAlpha.animateTo(1f, tween(150))
            delay(2_000L)
            hintAlpha.animateTo(0f, tween(400))
        }
    }

    val finishNow by rememberUpdatedState<() -> Unit>({ session?.let { finish(it) } })
    val startGesture = Modifier.clickable(interactionSource = null, indication = null, role = Role.Button) { start() }
    // Press and hold: the fill follows the frame clock, not an animation, so it still takes 1.5 s with animations off.
    val holdGesture = Modifier
        .pointerInput(session?.id) {
            detectTapGestures(onPress = {
                // A summary up means it just ended; this press isn't another end.
                if (summary != null) return@detectTapGestures
                val from = fill.value // pressing again while it drains picks up from there
                val pressedAt = SystemClock.uptimeMillis() - (from * HOLD_MILLIS).toLong()
                val timer = scope.launch {
                    val t0 = withFrameMillis { it } - (from * HOLD_MILLIS).toLong()
                    var ticks = (from * 4).toInt()
                    while (true) {
                        // Frame time drives the fill; real time as well, so a stall in frames can't stop it short.
                        val held = maxOf(withFrameMillis { it } - t0, SystemClock.uptimeMillis() - pressedAt)
                        val p = (held / HOLD_MILLIS.toFloat()).coerceAtMost(1f)
                        fill.snapTo(p)
                        if (p >= 1f) {
                            finishNow()
                            break
                        }
                        if ((p * 4).toInt() > ticks) {
                            ticks = (p * 4).toInt()
                            beats.tick(ticks)
                        }
                    }
                }
                try {
                    tryAwaitRelease() // up, or slid off the button
                } finally {
                    if (timer.isActive) {
                        timer.cancel()
                        if (SystemClock.uptimeMillis() - pressedAt >= HOLD_MILLIS) {
                            finishNow() // held long enough; the frames just didn't keep up
                        } else {
                            scope.launch { fill.animateTo(0f, tween(250, easing = FastOutSlowInEasing)) }
                            hintKey++
                        }
                    }
                }
            })
        }
        // Holding doesn't work with a screen reader: a double tap, or the "End fast" action, asks first.
        .semantics(mergeDescendants = true) {
            role = Role.Button
            onClick(label = "End fast") { askToEnd = true; true }
            customActions = listOf(CustomAccessibilityAction("End fast") { askToEnd = true; true })
        }
    // START FAST stays until the bloom has faded, so its orange never frames HOLD TO STOP.
    val blooming by remember { derivedStateOf { halo.isRunning && (halo.targetValue == 1f || halo.value >= 0.2f) } }
    val buttonLabel = when {
        session == null || blooming -> "START FAST"
        elapsed < MIN_SAVED_FAST_MILLIS -> "HOLD TO STOP"
        elapsed < targetMillis -> "HOLD TO END EARLY"
        else -> "HOLD TO END"
    }

    // With mood on, the gaps above the week row give back the room its squares and yesterday line take (WeekRow).
    val tight = mood != null
    // The goals line (MOOD_SPEC §3.9) is laid out only while a goal on Today is due; its 18 dp are paid for by the
    // phase line's and the weekday letters' leadings, trimmed only then. Without it Today is exactly as before.
    val goalLine = mood?.goalLine
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(Palette.Background)
            .paperGrain(),
    ) {
        MistHeader(
            progress = progress,
            lift = { lift.value },
            hour = Instant.ofEpochMilli(now).atZone(ZoneId.systemDefault()).hour,
            onOpenSettings = onOpenSettings,
            backupNote = backupNote,
        )
        BoxWithConstraints(Modifier.weight(1f)) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .heightIn(min = maxHeight)
                    .padding(horizontal = 22.dp),
                verticalArrangement = Arrangement.SpaceBetween,
            ) {
                Column {
                    Row(
                        modifier = Modifier
                            .clickable(onClickLabel = "Change plan") { choosingPlan = true }
                            .padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("YOUR PLAN · $planLabel", style = labelStyle)
                        Icon(Icons.Outlined.KeyboardArrowDown, contentDescription = null, tint = Palette.Muted, modifier = Modifier.size(16.dp))
                    }
                    // Once a schedule is saved the line folds away gently rather than pulling the screen up in one frame.
                    AnimatedVisibility(
                        visible = !uiState.settings.schedule.isSet,
                        exit = shrinkVertically(tween(400)) + fadeOut(tween(300)),
                    ) {
                        // Hidden but still taking its space while a fast runs, so starting one doesn't move the screen.
                        SchedulePrompt(visible = session == null, tight = tight, onClick = { settingSchedule = true })
                    }
                    if (!tight) Spacer(Modifier.height(4.dp))
                    PhaseBoxesTracker(
                        FastTrack(
                            startMillis = session?.startEpochMillis ?: now,
                            elapsedMillis = session?.let { elapsed },
                            targetMillis = targetMillis,
                            now = now,
                        ),
                        firstSweep = { sweep.value },
                    )
                    Spacer(Modifier.height(if (tight) 6.dp else 10.dp))
                    // Two fixed single lines: the phase, the start moment or an end summary. Nothing here resizes.
                    // The words are the lit box's, so they always match the boxes; past the goal the boxes run on to
                    // the real phase, as the card and the widget say.
                    val phase = fastPhases(targetMillis, session?.let { elapsed }).let { it[it.indexForElapsed(elapsed)].phase }
                    val title = summary?.let { Line(it.title, Palette.Ink, dot = it.goalMet) } ?: when {
                        session == null -> Line("Not fasting", Palette.Ink)
                        elapsed >= targetMillis -> Line("Goal reached", Palette.Ink, dot = true)
                        else -> Line(phase.title, Palette.AccentText)
                    }
                    val body = summary?.body ?: when {
                        session == null -> "Start when your last meal is done."
                        begun -> "Fast begun · ${clock(session.startEpochMillis)}"
                        else -> phase.body
                    }
                    val lineStyle = LocalTextStyle.current.copy(fontFamily = Hanken)
                    FadeThrough(title, millis = 300) { line ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            if (line.dot) {
                                Box(Modifier.size(8.dp).clip(CircleShape).background(Palette.Accent))
                                Spacer(Modifier.width(8.dp))
                            }
                            FitText(line.text, lineStyle.copy(fontWeight = FontWeight.Medium, fontSize = 26.sp, color = line.color))
                        }
                    }
                    // With goals, Hanken's own line (1.3 × 15sp: 31.2 → 25.4 dp at font 1.3) in place of bodyLarge's 24sp.
                    // In sp like bodyLarge's, not em, so it doesn't follow FitText's font size when a long summary shrinks.
                    val bodyStyle = lineStyle.copy(fontSize = 15.sp, color = Palette.Muted, lineHeight = if (goalLine != null) 19.5.sp else lineStyle.lineHeight)
                    FadeThrough(body, millis = 300, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) {
                        FitText(it, bodyStyle)
                    }
                    Spacer(Modifier.height(if (tight) 4.dp else 8.dp))
                    if (goalLine != null) GoalsLine(goalLine, onClick = { showingGoals = true })
                }
                WeekThenTimes(stats, mood, moodSheets, trimLetters = goalLine != null)
            }
        }
        // The button stays pinned so it is always on screen, whatever the font size.
        Column(Modifier.padding(horizontal = 22.dp)) {
            // Always laid out, only faded in after an early release, so it never moves the button.
            FitText(
                "Keep holding until it fills",
                TextStyle(fontFamily = Hanken, fontSize = 13.sp, color = Palette.Muted, textAlign = TextAlign.Center),
                Modifier
                    .fillMaxWidth()
                    .padding(vertical = 4.dp)
                    .graphicsLayer { alpha = hintAlpha.value }
                    .clearAndSetSemantics {},
            )
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(54.dp)
                    // The START bloom: soft orange rings drawn outside the button, inside the space below it.
                    .drawBehind {
                        val a = halo.value
                        if (a > 0f) {
                            for (i in 1..6) {
                                val d = (2 * i).dp.toPx()
                                drawRoundRect(
                                    Palette.Accent.copy(alpha = 0.08f * a),
                                    topLeft = Offset(-d, -d),
                                    size = Size(size.width + 2 * d, size.height + 2 * d),
                                    cornerRadius = CornerRadius(4.dp.toPx() + d),
                                )
                            }
                        }
                    }
                    .clip(RoundedCornerShape(4.dp))
                    .drawBehind {
                        drawRect(Palette.Button)
                        if (fill.value > 0f) drawRect(Palette.AccentText, size = size.copy(width = size.width * fill.value))
                    }
                    .then(if (session == null) startGesture else holdGesture)
                    .padding(horizontal = 24.dp),
                contentAlignment = Alignment.Center,
            ) {
                FadeThrough(buttonLabel, millis = 300, contentAlignment = Alignment.Center) {
                    FitText(it, TextStyle(fontFamily = Hanken, fontWeight = FontWeight.SemiBold, letterSpacing = 1.6.sp, fontSize = 15.sp, color = Color.White))
                }
            }
            Spacer(Modifier.height(16.dp))
        }
    }

    if (askToEnd && session != null) {
        val at = hoursMinutes((elapsed / 60_000L).toInt())
        val goal = hoursMinutes((targetMillis / 60_000L).toInt())
        val stopping = elapsed < MIN_SAVED_FAST_MILLIS
        val (title, text) = when {
            stopping -> "Stop this fast?" to "It's at $at. Fasts under 10h aren't saved."
            elapsed < targetMillis -> "End your fast early?" to "You're at $at of $goal. It will be saved."
            else -> "End your fast?" to "You're at $at. Your $goal goal is met."
        }
        ConfirmDialog(
            title = title,
            text = text,
            confirmLabel = if (stopping) "Stop" else "End fast",
            dismissLabel = "Keep fasting",
            confirmColor = Palette.Button,
            onConfirm = {
                askToEnd = false
                finish(session)
            },
            onDismiss = { askToEnd = false },
        )
    }
    if (choosingPlan) {
        PlanSheet(uiState, viewModel, onDismiss = { choosingPlan = false })
    }
    if (showingGoals && mood != null) {
        GoalsSheet(mood.todayGoals, mood.today, onDismiss = { showingGoals = false })
    }
    if (settingSchedule) {
        ScheduleSheet(uiState.settings.schedule, onSave = viewModel::setSchedule, onDismiss = { settingSchedule = false })
    }
    // Tapping the start time opens the time wheel directly; the end follows the plan.
    editing?.let { active ->
        DateTimeWheelSheet(
            title = "Started",
            epochMillis = active.startEpochMillis,
            onDismiss = { editing = null },
            onPicked = { picked ->
                val start = picked.coerceAtMost(System.currentTimeMillis())
                viewModel.editFast(active.id, start, start + active.displayTargetSeconds() * 1_000L)
                editing = null
            },
        )
    }
}

private const val HOLD_MILLIS = 1_500L

/** A phase edge counts as "just now" this long after it; the clock ticks each second while Today is showing. */
private const val PHASE_TICK_WINDOW_MILLIS = 5_000L

/**
 * Swaps text by fading the old one out, then the new one in, so two lines never overlap mid-swap.
 * No size animation: every slot using it is a fixed single line.
 */
@Composable
private fun <T> FadeThrough(
    target: T,
    millis: Int,
    modifier: Modifier = Modifier,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable (T) -> Unit,
) {
    AnimatedContent(
        targetState = target,
        modifier = modifier,
        transitionSpec = { (fadeIn(tween(millis / 2, delayMillis = millis / 2)) togetherWith fadeOut(tween(millis / 2))).using(null) },
        contentAlignment = contentAlignment,
        label = "fade through",
    ) { content(it) }
}

/** How soon after a START tap the fast must appear to get the moment; also blocks a second start from a double tap. */
private const val MOMENT_WINDOW_MILLIS = 2_000L

private data class Line(val text: String, val color: Color, val dot: Boolean = false)

/** What Today says for a few seconds after a fast ends: [title] on the phase line and [body] under it. */
internal data class EndSummary(val title: String, val body: String, val goalMet: Boolean, val saved: Boolean)

/** The same 10h rule [org.myfastingapp.app.data.FastRepository.endActiveFast] saves by, so the words match what happened. */
internal fun endSummary(elapsedMillis: Long, targetMillis: Long): EndSummary {
    val at = hoursMinutes((elapsedMillis / 60_000L).toInt())
    return when {
        elapsedMillis < 60_000L -> EndSummary("Stopped.", "Fasts under 10h aren't saved.", goalMet = false, saved = false)
        elapsedMillis < MIN_SAVED_FAST_MILLIS -> EndSummary("Stopped at $at.", "Fasts under 10h aren't saved.", goalMet = false, saved = false)
        elapsedMillis < targetMillis -> EndSummary("Ended at $at.", "That still counts.", goalMet = false, saved = true)
        else -> EndSummary("Fast complete · $at", "Break it gently when you're ready.", goalMet = true, saved = true)
    }
}

/**
 * The three haptic beats: a slow swell and a soft tick for START, light ticks while holding, and one settled
 * click at the end. Composed where the vibrator supports it (the Pixel); the view's haptics otherwise.
 * ponytail: the start halo rises in 450 ms to land its tick on SLOW_RISE's peak; if it feels off on a phone,
 * tune the halo to Vibrator.getPrimitiveDurations(PRIMITIVE_SLOW_RISE).
 */
// The ids are only the PRIMITIVE_* constants, passed as plain arrays (lint can't follow them through an
// IntArray). Primitives the phone doesn't support fall back to the platform haptic.
@SuppressLint("WrongConstant")
private class Beats(context: Context, private val fallback: HapticFeedback) {
    private val vibrator: Vibrator? = context.getSystemService(VibratorManager::class.java)?.defaultVibrator

    fun begin() = play(HapticFeedbackType.Confirm, intArrayOf(PRIMITIVE_SLOW_RISE, PRIMITIVE_TICK), floatArrayOf(0.5f, 0.7f), intArrayOf(0, 0))

    /** [step] is 1, 2 or 3 at a quarter, half and three quarters of the hold. */
    fun tick(step: Int) = play(HapticFeedbackType.SegmentTick, intArrayOf(PRIMITIVE_LOW_TICK), floatArrayOf(0.2f + 0.1f * step), intArrayOf(0))

    fun settle() = play(HapticFeedbackType.Confirm, intArrayOf(PRIMITIVE_CLICK, PRIMITIVE_LOW_TICK), floatArrayOf(0.6f, 0.25f), intArrayOf(0, 70))

    private fun play(type: HapticFeedbackType, ids: IntArray, scales: FloatArray, delays: IntArray) {
        val v = vibrator
        if (v != null && v.areAllPrimitivesSupported(*ids)) {
            val composition = VibrationEffect.startComposition()
            for (i in ids.indices) composition.addPrimitive(ids[i], scales[i], delays[i])
            // Touch usage, so the phone's "Touch feedback" switch turns these off too.
            v.vibrate(composition.compose(), VibrationAttributes.createForUsage(VibrationAttributes.USAGE_TOUCH))
        } else {
            fallback.performHapticFeedback(type)
        }
    }
}

@Composable
private fun rememberBeats(): Beats {
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    return remember(context, haptics) { Beats(context, haptics) }
}

/** Until a schedule is saved: one quiet line asking for it, with "Set a time" in orange. */
@Composable
private fun SchedulePrompt(visible: Boolean, tight: Boolean, onClick: () -> Unit) {
    val style = TextStyle(fontFamily = Hanken, fontSize = 13.sp, color = Palette.Muted)
    BasicText(
        buildAnnotatedString {
            append("When do you usually start? ")
            withStyle(SpanStyle(color = Palette.AccentText, fontWeight = FontWeight.Medium)) { append("Set a time") }
        },
        style = style,
        softWrap = false,
        maxLines = 1,
        autoSize = TextAutoSize.StepBased(minFontSize = style.fontSize * 0.6f, maxFontSize = style.fontSize, stepSize = 0.5.sp),
        modifier = Modifier
            .graphicsLayer { alpha = if (visible) 1f else 0f }
            .then(if (visible) Modifier.clickable(onClickLabel = "Set a time", onClick = onClick) else Modifier.clearAndSetSemantics {})
            .padding(vertical = if (tight) 2.dp else 4.dp),
    )
}

/**
 * The mountain photo with drifting fog and breaking sunlight. Fog thins and the sun strengthens as
 * [progress] (0 to 1 through the planned fast) grows, so the header quietly mirrors how far along you are.
 * [lift] briefly brightens it past that: on START, and fading back when a fast ends.
 */
@Composable
private fun MistHeader(progress: Float, lift: () -> Float, hour: Int, onOpenSettings: () -> Unit, backupNote: String?) {
    val drift = rememberDriftSeconds()
    val statusBar = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(112.dp + statusBar)
            .clipToBounds(),
    ) {
        Image(
            painter = painterResource(R.drawable.mist_mountains),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            alignment = Alignment.BottomCenter,
            modifier = Modifier.fillMaxSize(),
        )
        // The light on the ridges follows your actual day: warm dawn, clear day, amber evening, blue night.
        val daylight = daylightTint(hour)
        if (daylight != Color.Transparent) {
            Box(
                Modifier
                    .fillMaxSize()
                    .background(daylight),
            )
        }
        Canvas(Modifier.fillMaxSize()) {
            val t = drift.floatValue
            // max, not sum: when a fast ends, lift starts at the old progress while the fast may still be showing.
            val p = maxOf(progress, lift())
            // Sunlight from the top right: a warm glow plus a few slowly swaying rays.
            val sun = Offset(size.width * 0.84f, -size.height * 0.25f)
            val sunStrength = 0.15f + 0.85f * p
            drawCircle(
                Brush.radialGradient(
                    listOf(SunWarm.copy(alpha = 0.55f * sunStrength), SunWarm.copy(alpha = 0f)),
                    center = sun,
                    radius = size.width * 0.55f,
                ),
                radius = size.width * 0.55f,
                center = sun,
            )
            repeat(5) { i ->
                val sway = kotlin.math.sin(t * 0.35f + i * 1.7f) * 4f
                val shimmer = 0.7f + 0.3f * kotlin.math.sin(t * 0.6f + i * 2.3f)
                rotate(degrees = 118f + i * 11f + sway, pivot = sun) {
                    drawRect(
                        Brush.horizontalGradient(
                            listOf(SunWarm.copy(alpha = 0.18f * sunStrength * shimmer), SunWarm.copy(alpha = 0f)),
                            startX = sun.x,
                            endX = sun.x + size.width * 0.9f,
                        ),
                        topLeft = Offset(sun.x, sun.y - 5.dp.toPx()),
                        size = androidx.compose.ui.geometry.Size(size.width * 0.9f, 10.dp.toPx() + i * 2.dp.toPx()),
                    )
                }
            }
            // Three fog bands drifting at different speeds; they thin out as the fast progresses.
            // Never fully gone, so the header is always gently alive.
            val fogAlpha = 0.75f * (1f - 0.6f * p)
            listOf(
                Triple(0.48f, 16f, 0f),
                Triple(0.66f, 10f, 0.45f),
                Triple(0.84f, 6f, 0.8f),
            ).forEachIndexed { i, (yFrac, speedDp, phase) ->
                val span = size.width * 1.8f
                val x = ((t * speedDp.dp.toPx() + phase * span) % span) - size.width * 0.4f
                val center = Offset(x, size.height * yFrac)
                scale(scaleX = 3.2f, scaleY = 1f, pivot = center) {
                    drawCircle(
                        Brush.radialGradient(
                            listOf(FogWhite.copy(alpha = fogAlpha * (1f - i * 0.15f)), FogWhite.copy(alpha = 0f)),
                            center = center,
                            radius = size.height * 0.45f,
                        ),
                        radius = size.height * 0.45f,
                        center = center,
                    )
                }
            }
        }
        // Fade the photo into the page so the ridges dissolve into the mist background.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Brush.verticalGradient(0.35f to Color.Transparent, 1f to Palette.Background)),
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .statusBarsPadding()
                .padding(start = 22.dp, end = 10.dp, top = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Wordmark(Modifier.weight(1f))
            IconButton(onClick = onOpenSettings) {
                Icon(Icons.Outlined.Settings, contentDescription = "Settings", tint = Palette.Muted)
            }
        }
        // Over the mist under the wordmark, so it comes and goes without moving anything.
        backupNote?.let {
            BackupAlert(
                it,
                Modifier
                    .align(Alignment.BottomStart)
                    .padding(start = 22.dp, end = 22.dp, bottom = 4.dp)
                    .clickable(onClickLabel = "Open Settings", onClick = onOpenSettings),
                fitLines = 2,
            )
        }
    }
}

private val SunWarm = Color(0xFFFFE6CC)

private fun daylightTint(hour: Int): Color = when (hour) {
    in 5..7 -> Color(0xFFFFD9C2).copy(alpha = 0.22f)
    in 8..16 -> Color.Transparent
    in 17..19 -> Color(0xFFFFC98A).copy(alpha = 0.20f)
    else -> Color(0xFF3B5578).copy(alpha = 0.22f)
}
private val FogWhite = Color(0xFFF7FAFB)

/**
 * Seconds since the screen appeared, ticking about 15 times a second while visible. Slow drift needs no
 * more, and it stops entirely in the background. Read it only inside draw code so ticks redraw, not recompose.
 */
@Composable
private fun rememberDriftSeconds(): androidx.compose.runtime.FloatState {
    val seconds = remember { androidx.compose.runtime.mutableFloatStateOf(0f) }
    val lifecycleOwner = LocalLifecycleOwner.current
    LaunchedEffect(lifecycleOwner) {
        val origin = System.nanoTime()
        lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                seconds.floatValue = (System.nanoTime() - origin) / 1_000_000_000f
                delay(66L)
            }
        }
    }
    return seconds
}

private class TodayStats(
    val started: String?,
    val ends: String?,
    val weights: List<WeightEntry>,
    val unit: WeightUnit,
    val sessions: List<FastSession>,
    val now: Long,
    val onEditTimes: () -> Unit,
) {
    val latestWeight: WeightEntry? = weights.maxByOrNull { it.recordedEpochMillis }
    val weightText: String = latestWeight?.let { formatWeight(it.weightKg, unit, 1) } ?: "—"
}

@Composable
internal fun Rule() {
    Box(
        Modifier
            .fillMaxWidth()
            .height(1.dp)
            .background(Palette.Rule),
    )
}

@Composable
internal fun StatCell(label: String, value: String, modifier: Modifier = Modifier, onClick: (() -> Unit)? = null, padding: Dp = 8.dp) {
    val clickModifier = if (onClick != null) Modifier.clickable(onClickLabel = "Edit fast times", onClick = onClick) else Modifier
    Column(modifier.then(clickModifier).padding(vertical = padding)) {
        FitText(label, labelStyle)
        Spacer(Modifier.height(4.dp))
        FitText(value, valueStyle)
    }
}

@Composable
internal fun RowScope.FaintDivider() {
    Box(
        Modifier
            .padding(horizontal = 10.dp)
            .width(1.dp)
            .height(34.dp)
            .align(Alignment.CenterVertically)
            .background(Palette.Rule.copy(alpha = 0.6f)),
    )
}

@Composable
private fun TimesRow(stats: TodayStats, tight: Boolean) {
    val padding = if (tight) 4.dp else 8.dp
    Row(Modifier.fillMaxWidth()) {
        StatCell("STARTED", stats.started ?: "—", Modifier.weight(1f), onClick = stats.onEditTimes, padding = padding)
        FaintDivider()
        StatCell("GOAL", stats.ends ?: "—", Modifier.weight(1f), onClick = stats.onEditTimes, padding = padding)
        FaintDivider()
        StatCell("WEIGHT", stats.weightText, Modifier.weight(1.1f), padding = padding)
    }
}

/**
 * This week Monday to Sunday, each fast on the day it started (as in Log): filled for a finished fast, orange for the
 * running one. With mood on, a mood
 * square under each letter, a tap on a day opens it, and a line under the squares for an open yesterday.
 */
@Composable
private fun WeekRow(stats: TodayStats, mood: MoodState?, moodSheets: MoodSheets?, trimLetters: Boolean) {
    val zone = ZoneId.systemDefault()
    val today = LocalDate.now(zone)
    val monday = today.with(DayOfWeek.MONDAY)
    // Only this week's; Today recomposes every second while a fast runs, and history can be years long.
    val fastDays = remember(stats.sessions, monday) {
        val weekStart = monday.atStartOfDay(zone).toInstant().toEpochMilli()
        stats.sessions
            .filter { it.endEpochMillis != null && it.startEpochMillis >= weekStart }
            .map { Instant.ofEpochMilli(it.startEpochMillis).atZone(zone).toLocalDate() }
            .toSet()
    }
    val activeDay = remember(stats.sessions) {
        stats.sessions.firstOrNull { it.isActive }?.let { Instant.ofEpochMilli(it.startEpochMillis).atZone(zone).toLocalDate() }
    }
    // The squares add 14 dp and the yesterday line one label line. With mood on, this row, the times row and the gaps
    // above them give about 26 dp back, so Today fits at font scale 1.3 with the schedule line, not fasting or with a
    // fast running, without scrolling (MOOD_SPEC §3.5; TodayMoodTest).
    val tight = mood != null
    Column(Modifier.padding(vertical = if (tight) 2.dp else 8.dp)) {
        FitText("THIS WEEK", labelStyle, Modifier.fillMaxWidth())
        Spacer(Modifier.height(if (tight) 2.dp else 8.dp))
        // The day columns are narrow, so a tap anywhere on the row opens the nearest day.
        val openDay: ((Int) -> Unit)? = if (mood != null && moodSheets != null) {
            { offset -> moodSheets.showDay(mood, monday.plusDays(offset.toLong()).toKotlinLocalDate()) }
        } else {
            null
        }
        val dayTaps = if (openDay == null) Modifier else Modifier.pointerInput(mood) {
            detectTapGestures { at ->
                val edge = 6.dp.toPx()
                openDay(((at.x - edge) / ((size.width - 2 * edge) / 6f)).roundToInt().coerceIn(0, 6))
            }
        }
        Row(Modifier.fillMaxWidth().then(dayTaps), horizontalArrangement = Arrangement.SpaceBetween) {
            (0..6).forEach { offset ->
                val day = monday.plusDays(offset.toLong())
                val isToday = day == today
                val moodDay = day.toKotlinLocalDate()
                val daySemantics = Modifier.semantics(mergeDescendants = true) {
                    val weekday = day.dayOfWeek.name.lowercase().replaceFirstChar { it.uppercase() }
                    val fast = when {
                        day == activeDay -> "fasting now"
                        day in fastDays -> "fasted"
                        else -> "no fast"
                    }
                    contentDescription = when {
                        day > today -> weekday
                        mood == null -> "$weekday: $fast"
                        else -> "$weekday: $fast, " + (mood.moodWord(moodDay)?.let { "mood $it" } ?: "no mood entry")
                    }
                    if (openDay != null && day <= today) onClick(label = "Open") { openDay(offset); true }
                }
                Column(daySemantics, horizontalAlignment = Alignment.CenterHorizontally) {
                    val dot = Modifier.size(12.dp).clip(CircleShape)
                    Box(
                        when {
                            day == activeDay -> dot.background(Palette.Accent)
                            day in fastDays -> dot.background(Palette.Button)
                            else -> dot.border(1.dp, Palette.Completed, CircleShape)
                        },
                    )
                    Spacer(Modifier.height(4.dp))
                    Text(
                        day.dayOfWeek.name.take(1),
                        fontFamily = Hanken,
                        fontSize = 11.sp,
                        color = if (isToday) Palette.Ink else Palette.Muted,
                        fontWeight = if (isToday) FontWeight.SemiBold else FontWeight.Normal,
                        // With the goals line, one label line (31.2 → 18.6 dp at font 1.3) in place of bodyLarge's 24sp.
                        lineHeight = if (trimLetters) 1.3.em else TextUnit.Unspecified,
                    )
                    if (mood != null) {
                        Spacer(Modifier.height(4.dp))
                        WeekMoodSquare(mood, moodDay)
                    }
                }
            }
        }
        if (mood != null) {
            // The yesterday line has its own full-width line under the squares, always laid out and blank while
            // yesterday has an entry: beside a 3-digit streak it would shrink, and appearing moves nothing.
            Box(Modifier.fillMaxWidth()) {
                FitText(" ", labelStyle, Modifier.clearAndSetSemantics {})
                if (moodSheets != null && mood.yesterdayIsOpen) YesterdayOpenLine(onClick = { moodSheets.showYesterday(mood) }, Modifier.matchParentSize())
            }
        }
    }
}

/** This week's fasts, then started, ends and weight closing the section above the button. */
@Composable
private fun WeekThenTimes(stats: TodayStats, mood: MoodState?, moodSheets: MoodSheets?, trimLetters: Boolean) {
    Column {
        Rule()
        WeekRow(stats, mood, moodSheets, trimLetters)
        Rule()
        TimesRow(stats, tight = mood != null)
        Rule()
    }
}

/** Single-line (or [maxLines]) text that shrinks down to 60% instead of wrapping mid-word or clipping. */
@Composable
internal fun FitText(text: String, style: TextStyle, modifier: Modifier = Modifier, maxLines: Int = 1, minLines: Int = 1) {
    BasicText(
        text = text,
        modifier = modifier,
        style = style,
        softWrap = false,
        maxLines = maxLines,
        minLines = minLines,
        autoSize = TextAutoSize.StepBased(minFontSize = style.fontSize * 0.6f, maxFontSize = style.fontSize, stepSize = 0.5.sp),
    )
}

internal fun clock(epochMillis: Long): String = clock(epochMillis, ZoneId.systemDefault())

internal fun clock(epochMillis: Long, zone: ZoneId): String = Instant.ofEpochMilli(epochMillis).atZone(zone).format(clockFormatter)

/** "8:00 PM" for 1200. */
internal fun clockAt(minuteOfDay: Int): String = LocalTime.of(minuteOfDay / 60, minuteOfDay % 60).format(clockFormatter)

/** "2h 5m", or just "56m" under an hour. */
internal fun hoursMinutes(minutes: Int): String = if (minutes < 60) "${minutes}m" else TimerMath.formatMinutes(minutes)

private fun ceilMinutes(millis: Long): Int = ((millis + 59_999L) / 60_000L).toInt()

/** What every tracker needs. [elapsedMillis] is null when not fasting; the plan then starts "now". */
internal class FastTrack(
    val startMillis: Long,
    val elapsedMillis: Long?,
    val targetMillis: Long,
    val now: Long,
) {
    val active = elapsedMillis != null
    private val elapsed = elapsedMillis ?: 0L
    val fraction = (elapsed.toDouble() / targetMillis.coerceAtLeast(1L)).toFloat()
    val timerText: String = hoursMinutes(((if (active) elapsed else targetMillis).coerceAtLeast(0L) / 60_000L).toInt())
    val remainingText: String = when {
        !active -> "planned"
        targetMillis - elapsed > 0 -> "${hoursMinutes(ceilMinutes(targetMillis - elapsed))} to go"
        else -> "${hoursMinutes(((elapsed - targetMillis) / 60_000L).toInt())} past goal"
    }
}

@Composable
private fun TimerRow(track: FastTrack) {
    Row(verticalAlignment = Alignment.Bottom) {
        ClockText(track.timerText)
        Spacer(Modifier.width(12.dp))
        // Swaps over about as long as the digits roll, so "planned" never sits beside an elapsed time.
        FadeThrough(
            track.remainingText,
            millis = 600,
            Modifier
                .weight(1f)
                .padding(bottom = 12.dp),
        ) {
            FitText(it, TextStyle(fontFamily = Hanken, fontSize = 18.sp, color = Palette.Muted))
        }
    }
}

/**
 * "14h 43m" (the same words as Log) with the digits display-sized and rolling up when they change, and the h and m
 * small beside them, so the biggest number on Today reads as a length, never as a clock time.
 */
@Composable
private fun ClockText(text: String) {
    // 64, not the old clock's 76: the h and m make it wider, and "11h 14m past goal" must still fit beside it.
    val size = with(LocalDensity.current) { 64.dp.toSp() }
    val style = TextStyle(
        fontFamily = Hanken,
        fontWeight = FontWeight.Light,
        // Already display-sized, so it doesn't grow further with the system font scale.
        fontSize = size,
        lineHeight = size,
        fontFeatureSettings = "tnum",
        color = Palette.Ink,
    )
    val unit = style.copy(fontSize = size * UNIT_SCALE, lineHeight = size * UNIT_SCALE, fontWeight = FontWeight.Normal, color = Palette.Muted)
    Row(verticalAlignment = Alignment.Bottom) {
        text.forEachIndexed { index, char ->
            when {
                char == ' ' -> Spacer(Modifier.width(6.dp))
                // Bottom-aligned, the small letters would sit on the big digits' descent; this lifts them to the baseline.
                !char.isDigit() -> Text(char.toString(), style = unit, modifier = Modifier.padding(start = 1.dp, bottom = 12.dp))
                else -> AnimatedContent(
                    targetState = char,
                    // A small left-to-right stagger, so 16h turning into 0m on START reads as one roll.
                    transitionSpec = {
                        val stagger = index * 50
                        (slideInVertically(tween(420, delayMillis = stagger)) { it / 2 } + fadeIn(tween(420, delayMillis = stagger))) togetherWith
                            (slideOutVertically(tween(420, delayMillis = stagger)) { -it / 2 } + fadeOut(tween(300, delayMillis = stagger)))
                    },
                    label = "digit",
                ) { digit ->
                    Text(digit.toString(), style = style, maxLines = 1)
                }
            }
        }
    }
}

private const val UNIT_SCALE = 0.4f

/** Orange NOW label and caret positioned at [fraction] of the available width; keeps its height when null. */
@Composable
private fun NowMarker(fraction: Float?, alpha: () -> Float) {
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .height(22.dp),
    ) {
        if (fraction != null) {
            val markerX = maxWidth * fraction.coerceIn(0f, 1f)
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier = Modifier
                    .width(40.dp)
                    .offset(x = (markerX - 20.dp).coerceIn(0.dp, maxWidth - 40.dp))
                    .graphicsLayer { this.alpha = alpha() },
            ) {
                Text("NOW", style = labelStyle.copy(fontSize = 10.sp, color = Palette.AccentText))
                Canvas(Modifier.size(width = 8.dp, height = 5.dp)) {
                    drawPath(
                        Path().apply {
                            moveTo(0f, 0f)
                            lineTo(size.width, 0f)
                            lineTo(size.width / 2f, size.height)
                            close()
                        },
                        color = Palette.Accent,
                    )
                }
            }
        }
    }
}

/**
 * The plan's phase boxes with the hours written inside; done boxes fill grey-blue, the current one orange.
 * [firstSweep] below 1 draws the first box filling from the left, for the START moment.
 */
@Composable
private fun PhaseBoxesTracker(track: FastTrack, firstSweep: () -> Float) {
    val phases = fastPhases(track.targetMillis, track.elapsedMillis)
    val current = track.elapsedMillis?.let { phases.indexForElapsed(it) }
    // One soft tick when a new phase begins while you're looking: not on first show or when starting, and not when
    // switching plans or coming back to the app moves the lit box to a phase that began a while ago.
    val haptics = LocalHapticFeedback.current
    var lastPhase by remember { mutableStateOf(current) }
    LaunchedEffect(current) {
        val justBegan = current != null && track.elapsedMillis!! - phases[current].startMillis < PHASE_TICK_WINDOW_MILLIS
        if (justBegan && lastPhase != null && current != lastPhase) haptics.performHapticFeedback(HapticFeedbackType.Confirm)
        lastPhase = current
    }
    Column {
        TimerRow(track)
        Spacer(Modifier.height(6.dp))
        NowMarker(current?.let { (it + 0.5f) / phases.size }, alpha = { ((firstSweep() - 0.5f) * 2f).coerceIn(0f, 1f) })
        Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            phases.forEachIndexed { index, box ->
                val isNow = index == current
                val done = current != null && index < current
                // Boxes ease into their new color, so a phase change reads as a small arrival.
                val fill by animateColorAsState(
                    when {
                        isNow -> Palette.AccentText
                        done -> Palette.Completed
                        else -> Palette.Surface
                    },
                    animationSpec = tween(700),
                    label = "phase box",
                )
                val ink by animateColorAsState(
                    when {
                        isNow -> Color.White
                        done -> Palette.Ink
                        else -> Palette.Muted
                    },
                    animationSpec = tween(700),
                    label = "phase box text",
                )
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(34.dp)
                        .semantics { contentDescription = box.spoken(lit = isNow) }
                        .clip(RoundedCornerShape(2.dp))
                        .then(
                            if (index == 0 && isNow) {
                                Modifier.drawBehind {
                                    val s = firstSweep()
                                    if (s < 1f) {
                                        drawRect(Palette.Surface)
                                        drawRect(Palette.AccentText, size = size.copy(width = size.width * s))
                                    } else {
                                        drawRect(fill)
                                    }
                                }
                            } else {
                                Modifier.background(fill)
                            },
                        )
                        .then(if (!isNow && !done) Modifier.border(1.dp, Palette.Rule, RoundedCornerShape(2.dp)) else Modifier),
                    contentAlignment = Alignment.Center,
                ) {
                    FitText(
                        box.label,
                        TextStyle(
                            fontFamily = Hanken,
                            fontSize = 13.sp,
                            fontWeight = if (isNow) FontWeight.SemiBold else FontWeight.Normal,
                            fontFeatureSettings = "tnum",
                            color = ink,
                        ),
                    )
                }
            }
        }
        Spacer(Modifier.height(6.dp))
        PhaseNames(phases, current)
    }
}

@Composable
private fun PhaseNames(phases: List<PhaseBox>, current: Int?) {
    Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        phases.forEachIndexed { index, box ->
            val highlight = index == current
            FitText(
                box.phase.title.removeSuffix(" fast").replace(" ", "\n"),
                TextStyle(
                    fontFamily = Hanken,
                    fontSize = 11.sp,
                    lineHeight = 13.sp,
                    textAlign = TextAlign.Center,
                    fontWeight = if (highlight) FontWeight.SemiBold else FontWeight.Normal,
                    color = if (highlight) Palette.AccentText else Palette.Ink,
                ),
                Modifier.weight(1f),
                maxLines = 2,
                minLines = 2,
            )
        }
    }
}
