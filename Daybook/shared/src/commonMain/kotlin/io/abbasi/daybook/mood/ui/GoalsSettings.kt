package io.abbasi.daybook.mood.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.GOAL_STRIP
import io.abbasi.daybook.mood.GOAL_WEEK
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.GoalStats
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.activityIcon
import io.abbasi.daybook.mood.goalDetailLine
import io.abbasi.daybook.mood.goalFrequency
import io.abbasi.daybook.mood.goalMetLine
import io.abbasi.daybook.mood.goalPeriodsText
import io.abbasi.daybook.mood.isEnded
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.painterResource

// Settings → Mood → Goals (MOOD_SPEC §3.9, the owner's board P): Active with its ON TODAY switches, Ended folded, + GOAL
// in two steps, and a goal's sheet with its weeks. Every control is laid out up front, so a choice changes a fill or a
// word, never a position.

/** Settings → Mood's row: "Goals · 4 active ›". */
@Composable
internal fun GoalsRow(active: Int, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clickable(role = Role.Button, onClick = onClick).testTag("goals-row"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("Goals", color = Mist.Ink, fontWeight = FontWeight.SemiBold)
        Text(" · $active active", color = SETTINGS_MUTED, modifier = Modifier.weight(1f))
        Chevron(14.dp, SETTINGS_MUTED, pointsRight = true)
    }
}

/** The Goals screen, in Settings' place. Its sheets open over it. */
@Composable
fun GoalsScreen(state: MoodState, viewModel: MoodViewModel, onBack: () -> Unit) {
    val type = moodType()
    var adding by remember { mutableStateOf(false) }
    var shown by remember { mutableStateOf<String?>(null) }
    var editing by remember { mutableStateOf<String?>(null) }
    var endedOpen by rememberSaveable { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 18.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.fillMaxWidth().heightIn(min = 49.dp), verticalAlignment = Alignment.CenterVertically) {
            // The arrow's glyph lines up with the cards' edge, as Android's own back buttons do.
            Box(
                Modifier.offset(x = (-12).dp).size(48.dp).clip(CircleShape).clickable(onClick = onBack).semantics { contentDescription = "Back" },
                contentAlignment = Alignment.Center,
            ) { BackArrow(Mist.Ink) }
            Text(
                "Goals", style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold, color = Mist.Ink,
                modifier = Modifier.offset(x = (-12).dp).weight(1f),
            )
            QuietAction("Goal", onClick = { adding = true }, modifier = Modifier.offset(x = 8.dp).testTag("add-goal"))
        }
        Text("A day counts when that day's entry has the activity. Ending a goal keeps its history.", color = SETTINGS_MUTED, style = MaterialTheme.typography.bodySmall)
        GoalsCard {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Active", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = Mist.Ink, modifier = Modifier.weight(1f))
                BasicText("ON TODAY", style = type.label)
            }
            if (state.activeGoals.isEmpty()) {
                Text(
                    if (state.endedGoals.isEmpty()) "No goals yet. + GOAL makes one from an activity." else "No active goals. + GOAL makes one, or start an ended one again.",
                    color = SETTINGS_MUTED, style = MaterialTheme.typography.bodySmall,
                )
            }
            state.activeGoals.forEach { goal ->
                val name = state.goalName(goal)
                GoalRow(goal, state, goalFrequency(goal), onClick = { shown = goal.uid }) {
                    Switch(
                        checked = goal.uid !in state.prefs.hiddenGoals,
                        onCheckedChange = { viewModel.setGoalOnToday(goal.uid, it) },
                        colors = settingsSwitchColors(),
                        modifier = Modifier.testTag("on-today-${goal.uid}").semantics { contentDescription = "Show $name on Today" },
                    )
                }
            }
        }
        if (state.endedGoals.isNotEmpty()) {
            GoalsCard {
                Row(
                    Modifier.fillMaxWidth().clickable(onClickLabel = if (endedOpen) "Fold" else "Show them") { endedOpen = !endedOpen }.testTag("ended-row"),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Ended", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold, color = Mist.Ink, modifier = Modifier.weight(1f))
                    BasicText("${state.endedGoals.size}", style = type.label.copy(color = Mist.Ink))
                    Spacer(Modifier.width(8.dp))
                    Chevron(14.dp, Mist.Muted, pointsRight = !endedOpen)
                }
                if (endedOpen) {
                    state.endedGoals.forEach { goal ->
                        // Each part keeps its words together, so a wrap falls after a "·", never inside a date.
                        val detail = goalDetailLine(goal, state.today).removeSuffix(" · ended").split(" · ").joinToString(" · ") { it.replace(' ', '\u00A0') }
                        GoalRow(goal, state, detail, onClick = { shown = goal.uid }) {}
                    }
                }
            }
        }
    }
    if (adding) GoalSheet(state, viewModel, goal = null) { adding = false }
    editing?.let { uid -> state.goals.firstOrNull { it.uid == uid }?.let { GoalSheet(state, viewModel, it) { editing = null } } }
    shown?.let { uid ->
        state.goals.firstOrNull { it.uid == uid }?.let { goal ->
            GoalDetailSheet(goal, state, viewModel, onEdit = { editing = uid }) { shown = null }
        }
    }
}

internal fun MoodState.activityOf(goal: Goal): Activity? = activities.firstOrNull { it.uid == goal.activityUid }

/** The goal's own name, or its activity's. */
internal fun MoodState.goalName(goal: Goal): String = goal.name.ifEmpty { activityOf(goal)?.name.orEmpty() }

/** Settings' card look: white, 18 dp corners, a 1 dp shadow, 12 dp inside and 8 dp between rows. */
@Composable
private fun GoalsCard(content: @Composable ColumnScope.() -> Unit) {
    Surface(Modifier.fillMaxWidth(), RoundedCornerShape(18.dp), Color.White, shadowElevation = 1.dp) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp), content = content)
    }
}

/** A goal in the list: its activity's icon in a ring, its name (long ones wrap) and [detail]. A tap opens its sheet. */
@Composable
private fun GoalRow(goal: Goal, state: MoodState, detail: String, onClick: () -> Unit, trailing: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).clickable(onClick = onClick).testTag("goal-${goal.uid}"),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        GoalRing(state.activityOf(goal), 40.dp, filled = false)
        Column(Modifier.weight(1f)) {
            Text(state.goalName(goal), color = Mist.Ink, fontWeight = FontWeight.SemiBold)
            Text(detail, color = SETTINGS_MUTED, style = MaterialTheme.typography.bodySmall)
        }
        trailing()
    }
}

/** The activity's icon (or its first letter) in a pale ring, or white on slate when [filled]. */
@Composable
private fun GoalRing(activity: Activity?, size: Dp, filled: Boolean) {
    val type = moodType()
    Box(
        Modifier
            .size(size)
            .clip(CircleShape)
            .background(if (filled) Mist.Button else Color.Transparent)
            .then(if (filled) Modifier else Modifier.border(1.dp, Mist.Rule, CircleShape)),
        contentAlignment = Alignment.Center,
    ) {
        val tint = if (filled) Color.White else Mist.Muted
        val icon = activity?.let { activityIcon(it.icon) }
        if (icon != null) {
            Image(painterResource(icon), contentDescription = null, colorFilter = ColorFilter.tint(tint), modifier = Modifier.size(22.dp))
        } else {
            BasicText(activity?.name?.trim()?.take(1)?.uppercase().orEmpty(), style = type.text(17.sp, tint, FontWeight.Medium), modifier = Modifier.clearAndSetSemantics {})
        }
    }
}

// ---- + GOAL and EDIT ----

private enum class Often { EveryDay, SomeDays, Week, Month }

/** The sheet's choices. Each row keeps its own value, so switching rows loses nothing. */
private data class GoalDraft(
    val activityUid: String?,
    val often: Often = Often.EveryDay,
    val days: Set<String> = emptySet(),
    val week: Int = 3,
    val month: Int = 8,
    val onToday: Boolean = true,
) {
    val repeat: String get() = when (often) {
        Often.Week -> Goal.WEEKLY
        Often.Month -> Goal.MONTHLY
        else -> Goal.DAILY
    }
    val weekdays: List<String> get() = when (often) {
        Often.EveryDay -> GOAL_WEEK
        Often.SomeDays -> GOAL_WEEK.filter { it in days }
        else -> emptyList()
    }
    val times: Int get() = when (often) {
        Often.Week -> week
        Often.Month -> month
        else -> 1
    }
    val ready: Boolean get() = activityUid != null && (often != Often.SomeDays || days.isNotEmpty())
}

private fun draftOf(goal: Goal, onToday: Boolean): GoalDraft = when {
    goal.repeat == Goal.WEEKLY -> GoalDraft(goal.activityUid, Often.Week, week = goal.times, onToday = onToday)
    goal.repeat == Goal.MONTHLY -> GoalDraft(goal.activityUid, Often.Month, month = goal.times, onToday = onToday)
    goal.weekdays.isEmpty() || goal.weekdays.containsAll(GOAL_WEEK) -> GoalDraft(goal.activityUid, onToday = onToday)
    else -> GoalDraft(goal.activityUid, Often.SomeDays, goal.weekdays.toSet(), onToday = onToday)
}

/**
 * + GOAL ([goal] null): step 1 the entry sheet's activity grid, step 2 how often and Show on Today, then ADD GOAL. EDIT
 * opens step 2 with [goal]'s choices and saves on SAVE.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun GoalSheet(state: MoodState, viewModel: MoodViewModel, goal: Goal?, onDismiss: () -> Unit) {
    val type = moodType()
    val wasOnToday = goal != null && goal.uid !in state.prefs.hiddenGoals
    var draft by remember { mutableStateOf(goal?.let { draftOf(it, wasOnToday) } ?: GoalDraft(null)) }
    var step by remember { mutableIntStateOf(if (goal == null) 1 else 2) }
    var problem by remember { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    val sorted = activitySort(state)
    fun close() {
        scope.launch { sheetState.hide() }.invokeOnCompletion { onDismiss() }
    }
    fun save() {
        val uid = draft.activityUid ?: return
        saving = true
        val failed: (String) -> Unit = {
            problem = it
            saving = false
        }
        if (goal == null) {
            viewModel.addGoal(uid, draft.repeat, draft.weekdays, draft.times, draft.onToday, onAdded = { close() }, onFailure = failed)
        } else {
            val edited = goal.copy(activityUid = uid, repeat = draft.repeat, weekdays = draft.weekdays, times = draft.times)
            viewModel.editGoal(edited, onSaved = {
                if (draft.onToday != wasOnToday) viewModel.setGoalOnToday(goal.uid, draft.onToday)
                close()
            }, onFailure = failed)
        }
    }
    val title = if (goal == null) "New goal" else "Edit goal"
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = Mist.Background,
        dragHandle = { BottomSheetDefaults.DragHandle(color = Mist.Rule) },
    ) {
        // Step 2 is always laid out, hidden under step 1, so both steps are its height: picking an activity (or Change)
        // swaps the contents and never moves the sheet's top.
        Box(Modifier.paperGrain()) {
            val activity = state.activities.firstOrNull { it.uid == draft.activityUid }
            val activityName = activity?.name.orEmpty()
            val hidden = if (step == 1) Modifier.alpha(0f).clearAndSetSemantics {} else Modifier
            Column(hidden.verticalScroll(rememberScrollState()).padding(start = 22.dp, end = 22.dp, bottom = 24.dp)) {
                SheetTitle(title, if (goal == null) "2 OF 2" else null)
                Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    GoalRing(activity, 44.dp, filled = true)
                    FitText(activityName, type.text(16.sp, Mist.Ink, FontWeight.SemiBold), Modifier.weight(1f), maxLines = 2, wholeWords = true)
                    BasicText(
                        "Change",
                        style = type.text(16.sp, Mist.Accent, FontWeight.Medium),
                        modifier = Modifier.clip(RoundedCornerShape(4.dp)).clickable(onClickLabel = "Change activity") { step = 1 }.padding(vertical = 10.dp),
                    )
                }
                BasicText("HOW OFTEN", style = type.label, modifier = Modifier.padding(top = 22.dp, bottom = 8.dp))
                SheetRule()
                OftenRow("Every day", draft.often == Often.EveryDay, onSelect = { draft = draft.copy(often = Often.EveryDay) })
                OftenRow("Some weekdays", draft.often == Often.SomeDays, onSelect = { draft = draft.copy(often = Often.SomeDays) })
                Row(
                    Modifier.fillMaxWidth().padding(start = 34.dp, bottom = 6.dp).alpha(if (draft.often == Often.SomeDays) 1f else 0.45f),
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    GOAL_WEEK.forEach { day ->
                        DayChip(day, day in draft.days, Modifier.weight(1f)) { on ->
                            draft = draft.copy(often = Often.SomeDays, days = if (on) draft.days + day else draft.days - day)
                        }
                    }
                }
                OftenRow("Times a week", draft.often == Often.Week, onSelect = { draft = draft.copy(often = Often.Week) }) {
                    Stepper(draft.week, 1..6, dim = draft.often != Often.Week, "days a week") { draft = draft.copy(often = Often.Week, week = it) }
                }
                OftenRow("Times a month", draft.often == Often.Month, onSelect = { draft = draft.copy(often = Often.Month) }) {
                    Stepper(draft.month, 1..31, dim = draft.often != Often.Month, "days a month") { draft = draft.copy(often = Often.Month, month = it) }
                }
                Spacer(Modifier.height(6.dp))
                SheetRule()
                val line = when {
                    problem != null -> checkNotNull(problem)
                    draft.often == Often.SomeDays && draft.days.isEmpty() -> "Pick at least one day."
                    else -> goalMetLine(draft.repeat, draft.weekdays, draft.times, activityName).let {
                        if (goal == null) it else it.removeSuffix(" It starts counting today.") + " Its past ${if (draft.often == Often.Month) "months" else "weeks"} count this way too."
                    }
                }
                // Three lines always, shrinking to fit, so the switch and the button never move.
                FitText(
                    line, type.text(14.sp, if (problem != null) Mist.Ink else Mist.Muted).copy(lineHeight = 24.sp),
                    Modifier.fillMaxWidth().padding(top = 8.dp).testTag("goal-met-line"), maxLines = 3, minLines = 3, wholeWords = true,
                )
                Row(
                    Modifier.fillMaxWidth().padding(top = 10.dp).toggleable(draft.onToday, role = Role.Switch) { draft = draft.copy(onToday = it) },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(Modifier.weight(1f)) {
                        FitText("Show on Today", type.text(16.sp, Mist.Ink, FontWeight.SemiBold))
                        val others = state.todayGoals.size
                        FitText(
                            when {
                                !draft.onToday -> "Only here, in Settings"
                                goal != null -> "On Today's goals line"
                                others == 0 -> "The first goal there"
                                else -> "Joins your $others goal${if (others == 1) "" else "s"} there"
                            },
                            type.text(12.sp, SETTINGS_MUTED),
                        )
                    }
                    Switch(checked = draft.onToday, onCheckedChange = null, colors = settingsSwitchColors())
                }
                val enabled = draft.ready && !saving
                Box(
                    Modifier
                        .padding(top = 20.dp)
                        .fillMaxWidth()
                        .height(54.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(if (draft.ready) Mist.Button else Mist.Completed)
                        .clickable(enabled = enabled, role = Role.Button, onClick = ::save)
                        .testTag("goal-save"),
                    contentAlignment = Alignment.Center,
                ) {
                    FitText(if (goal == null) "ADD GOAL" else "SAVE", type.text(15.sp, Color.White, FontWeight.SemiBold).copy(letterSpacing = 1.6.sp))
                }
            }
            if (step == 1) {
                // Its empty pointerInput takes the taps meant for the hidden step 2 under it.
                Column(Modifier.matchParentSize().pointerInput(Unit) {}.padding(horizontal = 22.dp)) {
                    SheetTitle(title, if (goal == null) "1 OF 2" else null)
                    BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                        // The entry form's columns: five when a 60 dp cell fits.
                        val columns = if (maxWidth >= 300.dp) 5 else 4
                        LazyColumn(Modifier.fillMaxSize().testTag("goal-activities")) {
                            activityGrid(state, state.activities.filter { !it.archived }, setOfNotNull(draft.activityUid), columns, sorted, viewModel, onToggle = { uid ->
                                draft = draft.copy(activityUid = uid)
                                problem = null
                                step = 2
                            })
                        }
                    }
                }
            }
        }
    }
}

/** "New goal" in the sheet's title size, with "2 OF 2" on the right. */
@Composable
private fun SheetTitle(title: String, step: String?) {
    val type = moodType()
    Row(Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        FitText(title, type.title, Modifier.weight(1f))
        if (step != null) BasicText(step, style = type.label)
    }
}

@Composable
private fun SheetRule() = Box(Modifier.fillMaxWidth().height(1.dp).background(Mist.Rule))

/** A HOW OFTEN choice: its radio, its words, and a stepper that is always there, dimmed until its row is picked. */
@Composable
private fun OftenRow(label: String, selected: Boolean, onSelect: () -> Unit, trailing: @Composable () -> Unit = {}) {
    val type = moodType()
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected, role = Role.RadioButton, onClick = onSelect),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        RadioButton(selected, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Mist.Button, unselectedColor = Mist.Muted))
        Spacer(Modifier.width(10.dp))
        FitText(label, type.text(16.sp, Mist.Ink, if (selected) FontWeight.Medium else FontWeight.Normal), Modifier.weight(1f))
        trailing()
    }
}

/** One of M T W T F S S: slate when picked. */
@Composable
private fun DayChip(day: String, on: Boolean, modifier: Modifier, onChange: (Boolean) -> Unit) {
    val type = moodType()
    val shape = RoundedCornerShape(18.dp)
    Box(
        modifier
            .height(36.dp)
            .clip(shape)
            .background(if (on) Mist.Button else Color.Transparent)
            .then(if (on) Modifier else Modifier.border(1.dp, Mist.Rule, shape))
            .toggleable(on, role = Role.Checkbox, onValueChange = onChange)
            .semantics { contentDescription = day.lowercase().replaceFirstChar { it.uppercase() } },
        contentAlignment = Alignment.Center,
    ) {
        BasicText(day.take(1), style = type.text(14.sp, if (on) Color.White else Mist.Muted, FontWeight.Medium), modifier = Modifier.clearAndSetSemantics {})
    }
}

/** − N +, from [range]; a tap on either button also picks its row. */
@Composable
private fun Stepper(value: Int, range: IntRange, dim: Boolean, unit: String, onChange: (Int) -> Unit) {
    val type = moodType()
    Row(Modifier.alpha(if (dim) 0.45f else 1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        StepCircle(plus = false, atEnd = value <= range.first, "Fewer $unit") { onChange((value - 1).coerceIn(range)) }
        BasicText("$value", style = type.text(20.sp).copy(textAlign = TextAlign.Center), modifier = Modifier.width(34.dp).testTag("stepper-$unit"))
        StepCircle(plus = true, atEnd = value >= range.last, "More $unit") { onChange((value + 1).coerceIn(range)) }
    }
}

@Composable
private fun StepCircle(plus: Boolean, atEnd: Boolean, spoken: String, onClick: () -> Unit) {
    val color = if (atEnd) Mist.Completed else Mist.Ink
    Box(
        Modifier.size(36.dp).clip(CircleShape).border(1.dp, Mist.Rule, CircleShape).clickable(onClick = onClick).semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        Canvas(Modifier.size(20.dp)) {
            val w = size.minDimension
            val stroke = 1.6.dp.toPx()
            drawLine(color, Offset(w * 0.22f, w / 2), Offset(w * 0.78f, w / 2), stroke, StrokeCap.Round)
            if (plus) drawLine(color, Offset(w / 2, w * 0.22f), Offset(w / 2, w * 0.78f), stroke, StrokeCap.Round)
        }
    }
}

/** "←", drawn like the other small glyphs so shared needs no icon library. */
@Composable
private fun BackArrow(color: Color) {
    Canvas(Modifier.size(24.dp)) {
        val w = size.minDimension
        val stroke = 1.9.dp.toPx()
        val tip = Offset(w * 0.19f, w / 2)
        drawLine(color, tip, Offset(w * 0.83f, w / 2), stroke, StrokeCap.Round)
        drawLine(color, tip, Offset(w * 0.5f, w * 0.19f), stroke, StrokeCap.Round)
        drawLine(color, tip, Offset(w * 0.5f, w * 0.81f), stroke, StrokeCap.Round)
    }
}

// ---- a goal's sheet ----

private val DELETE_RED = Color(0xFFB3261E)

/**
 * A goal's sheet: how often and since when, MET · LONGEST · DAYS, the last [GOAL_STRIP] weeks (months for a monthly
 * goal) with their months under them, then Edit and End goal, or for an ended goal Start again and Delete goal.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun GoalDetailSheet(goal: Goal, state: MoodState, viewModel: MoodViewModel, onEdit: () -> Unit, onDismiss: () -> Unit) {
    val type = moodType()
    val stats = remember(goal, state.goals, state.goalDays[goal.activityUid], state.today) { state.goalStats(goal) }
    val ended = goal.isEnded(state.today)
    val monthly = goal.repeat == Goal.MONTHLY
    val name = state.goalName(goal)
    var deleting by remember { mutableStateOf(false) }
    // The goal as it was before End goal, while this sheet stays open: End goal's pill becomes Undo.
    var before by remember { mutableStateOf<Goal?>(null) }
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    fun close(then: () -> Unit = {}) {
        scope.launch { sheetState.hide() }.invokeOnCompletion {
            onDismiss()
            then()
        }
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = Mist.Background,
        dragHandle = { BottomSheetDefaults.DragHandle(color = Mist.Rule) },
    ) {
        Column(Modifier.paperGrain().verticalScroll(rememberScrollState()).padding(start = 22.dp, end = 22.dp, bottom = 24.dp).testTag("goal-sheet")) {
            Row(Modifier.fillMaxWidth().padding(top = 18.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                GoalRing(state.activityOf(goal), 44.dp, filled = false)
                FitText(name, type.title, Modifier.weight(1f), maxLines = 2, wholeWords = true)
            }
            FitText(goalDetailLine(goal, state.today), type.text(14.sp, Mist.Muted).copy(lineHeight = 24.sp), Modifier.fillMaxWidth())
            Spacer(Modifier.height(14.dp))
            SheetRule()
            Row(Modifier.fillMaxWidth()) {
                Stat("MET", if (stats.of == 0) "—" else "${stats.met} of ${stats.of}", Modifier.weight(1f))
                FaintDivider()
                Stat("LONGEST", goalPeriodsText(stats.longest, goal), Modifier.weight(1f))
                FaintDivider()
                Stat("DAYS", grouped(stats.days), Modifier.weight(1f))
            }
            SheetRule()
            Row(Modifier.fillMaxWidth().padding(top = 22.dp, bottom = 8.dp)) {
                BasicText(if (monthly) "MONTHS MET" else "WEEKS MET", style = type.label, modifier = Modifier.weight(1f))
                BasicText(goalPeriodsText(stats.strip.size, goal).uppercase(), style = type.label)
            }
            Strip(stats, monthly)
            val between = if (monthly) "months" else "weeks"
            Text(
                if (ended) "Its days stay in your entries and in Trends. Start again counts from today; the $between in between aren't counted."
                else "Counted from your mood entries. Ending it keeps its history.",
                style = type.text(12.sp, SETTINGS_MUTED).copy(lineHeight = 16.sp, letterSpacing = 0.4.sp),
                modifier = Modifier.padding(top = 14.dp),
            )
            Row(Modifier.fillMaxWidth().padding(top = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val undo = before
                if (ended) {
                    Pill("Start again", filled = true, Modifier.weight(1f)) { close { viewModel.startGoalAgain(goal.uid) } }
                    if (undo != null) {
                        Pill("Undo", filled = false, Modifier.weight(1f)) {
                            before = null
                            viewModel.editGoal(undo, onFailure = {})
                        }
                    } else {
                        Pill("Delete goal", filled = false, Modifier.weight(1f)) { deleting = true }
                    }
                } else {
                    Pill("Edit", filled = true, Modifier.weight(1f)) { close(onEdit) }
                    // The sheet stays, and turns into the ended goal's: Start again is right there, and Undo where this was.
                    Pill("End goal", filled = false, Modifier.weight(1f)) {
                        before = goal
                        viewModel.endGoal(goal.uid)
                    }
                }
            }
        }
    }
    if (deleting) {
        MoodDialog(
            title = "Delete this goal?",
            text = "“$name” and its ${if (monthly) "months" else "weeks"} are removed from Goals. Its days stay in your entries and in Trends.",
            confirm = "Delete",
            dismiss = "Cancel",
            confirmColor = DELETE_RED,
            onConfirm = {
                deleting = false
                close { viewModel.deleteGoal(goal.uid) }
            },
            onDismiss = { deleting = false },
        )
    }
}

/** A label over a value, as Today's STARTED · ENDS · WEIGHT. */
@Composable
private fun Stat(label: String, value: String, modifier: Modifier) {
    val type = moodType()
    Column(modifier.padding(vertical = 4.dp).semantics(mergeDescendants = true) {}) {
        FitText(label, type.label)
        Spacer(Modifier.height(4.dp))
        FitText(value, type.text(20.sp))
    }
}

@Composable
private fun RowScope.FaintDivider() =
    Box(Modifier.align(Alignment.CenterVertically).padding(horizontal = 10.dp).width(1.dp).height(34.dp).background(Mist.Rule.copy(alpha = 0.6f)))

/**
 * One box per period, oldest first from the left: a met one filled slate, a missed one empty space with no outline, the
 * current one filled in proportion. Under it each month spans its weeks: "JUN" and "4 of 5"; for a monthly goal each year
 * spans its months: "2026" and "2 of 3".
 */
@Composable
private fun Strip(stats: GoalStats, monthly: Boolean) {
    val type = moodType()
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val gap = 3.dp
        val column = (maxWidth - gap * (GOAL_STRIP - 1)) / GOAL_STRIP
        Column {
            Row(
                Modifier.fillMaxWidth().height(28.dp).drawBehind {
                    drawRect(Mist.Rule, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx()))
                }.padding(bottom = 1.dp).clearAndSetSemantics {
                    contentDescription = "${stats.met} of the last ${stats.of} ${if (monthly) "months" else "weeks"} met" // the same count MET shows
                },
                horizontalArrangement = Arrangement.spacedBy(gap),
                verticalAlignment = Alignment.Bottom,
            ) {
                stats.strip.forEach { period ->
                    Box(Modifier.width(column).fillMaxHeight(period.fill).background(Mist.Muted, RoundedCornerShape(topStart = 2.dp, topEnd = 2.dp)))
                }
            }
            Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(gap)) {
                stats.months.forEach { month ->
                    val span = month.span
                    Column(
                        Modifier.width(column * span + gap * (span - 1)).drawBehind {
                            drawRect(Mist.Rule, Offset.Zero, Size(1.dp.toPx(), size.height))
                        }.padding(start = 6.dp),
                    ) {
                        // One box is too narrow for "OCT" and "1 of 1": a month (a year, for a monthly goal) with only one
                        // box on the strip keeps its tick and no words.
                        val words = span > 1
                        FitText(if (words) month.label else "", type.label)
                        FitText(if (words && month.of > 0) "${month.met} of ${month.of}" else "", type.text(12.sp, Mist.Ink))
                    }
                }
            }
        }
    }
}

/** A 38 dp pill: slate with white words, or a pale outline with slate words. */
@Composable
private fun Pill(label: String, filled: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val type = moodType()
    val shape = RoundedCornerShape(19.dp)
    Box(
        modifier
            .height(38.dp)
            .clip(shape)
            .background(if (filled) Mist.Button else Color.Transparent)
            .then(if (filled) Modifier else Modifier.border(1.dp, Mist.Rule, shape))
            .clickable(role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        FitText(label, type.text(14.sp, if (filled) Color.White else Mist.Button, FontWeight.Medium).copy(letterSpacing = 0.1.sp))
    }
}
