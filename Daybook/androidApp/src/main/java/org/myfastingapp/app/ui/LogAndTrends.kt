package org.myfastingapp.app.ui

import org.myfastingapp.app.domain.displayPlanName
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import kotlinx.coroutines.flow.first
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.ui.LogMoodSquare
import io.abbasi.daybook.mood.ui.weekMood
import kotlinx.coroutines.launch
import kotlinx.datetime.toKotlinLocalDate
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.FastingPhases
import org.myfastingapp.app.domain.MIN_SAVED_FAST_MILLIS
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightTrendCalculator
import org.myfastingapp.app.domain.WeightUnit
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlin.math.abs
import kotlin.math.ceil

private val rangeDayFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM d")
private val monthFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM")
private val monthYearFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM yyyy")
private val smallStyle = TextStyle(fontFamily = Hanken, fontSize = 12.sp, color = Palette.Muted, fontFeatureSettings = "tnum")

@Composable
internal fun ScreenTitle(title: String, actions: @Composable RowScope.() -> Unit = {}) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 18.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(title, fontFamily = Hanken, fontWeight = FontWeight.Light, fontSize = 36.sp, color = Palette.Ink, modifier = Modifier.weight(1f))
        actions()
    }
}

/** A text action with an orange plus, instead of a heavy button. */
@Composable
private fun QuietAction(label: String, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .heightIn(min = 48.dp)
            .clip(RoundedCornerShape(4.dp))
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("+", color = Palette.Accent, fontFamily = Hanken, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
        Spacer(Modifier.width(5.dp))
        Text(label.uppercase(), style = labelStyle.copy(color = Palette.Ink))
    }
}

@Composable
private fun SectionLabel(left: String, right: String? = null) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 22.dp, bottom = 6.dp),
    ) {
        FitText(left, labelStyle, Modifier.weight(1f))
        right?.let { FitText(it, labelStyle) }
    }
}

// ---------------------------------------------------------------- Log

@Composable
internal fun LogScreen(uiState: MyFastingAppUiState, viewModel: MyFastingAppViewModel, mood: MoodState? = null) {
    var editing by remember { mutableStateOf<FastSession?>(null) }
    var loggingFast by remember { mutableStateOf(false) }
    var loggingWeight by remember { mutableStateOf(false) }
    var deletingFast by remember { mutableStateOf<FastSession?>(null) }
    var deletingWeight by remember { mutableStateOf<WeightEntry?>(null) }
    val now = System.currentTimeMillis()
    val zone = ZoneId.systemDefault()
    val weeks = remember(uiState.sessions) { groupByWeek(uiState.sessions, zone) }
    val weightMonths = remember(uiState.weights) { groupWeightsByMonth(uiState.weights, zone) }
    val unit = uiState.settings.weightUnit

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(start = 22.dp, end = 22.dp, bottom = 24.dp),
    ) {
        item {
            ScreenTitle("Log") {
                QuietAction("Fast") { loggingFast = true }
                QuietAction("Weight") { loggingWeight = true }
            }
            Rule()
            Row(Modifier.fillMaxWidth()) {
                StatCell("FASTS", uiState.stats.completedCount.toString(), Modifier.weight(1f))
                FaintDivider()
                StatCell("STREAK", uiState.stats.currentStreakDays.let { if (it == 1) "1 day" else "$it days" }, Modifier.weight(1f))
                FaintDivider()
                StatCell("AVERAGE", hoursMinutes(uiState.stats.averageMinutes.toInt()), Modifier.weight(1f))
            }
            Rule()
        }
        if (uiState.sessions.isEmpty()) {
            item {
                Text(
                    "No fasts yet. Your first one lands here.",
                    style = smallStyle.copy(fontSize = 14.sp),
                    modifier = Modifier.padding(vertical = 28.dp),
                )
            }
        }
        weeks.forEach { (monday, label, sessions) ->
            // With mood on, the week's mood on the right: "good · 3.9" (MOOD_SPEC §3.6).
            item(key = "week-$monday") { SectionLabel(label, mood?.weekMood(monday.toKotlinLocalDate())) }
            itemsIndexed(sessions, key = { _, session -> "fast-${session.id}" }) { _, session ->
                FastLogRow(session, now, onEdit = { editing = session }, mood = mood)
                Rule()
            }
        }
        weightMonths.forEachIndexed { month, (yearMonth, label, entries) ->
            item(key = "weights-$yearMonth") { SectionLabel(if (month == 0) "WEIGHTS · $label" else label) }
            itemsIndexed(entries, key = { _, entry -> "weight-${entry.id}" }) { index, entry ->
                val previous = entries.getOrNull(index + 1) ?: weightMonths.getOrNull(month + 1)?.third?.firstOrNull()
                WeightLogRow(entry, previous = previous, unit = unit, onDelete = { deletingWeight = entry })
                Rule()
            }
        }
    }

    editing?.let { session ->
        EditFastDialog(
            session = session,
            onDismiss = { editing = null },
            onSave = { start, end ->
                viewModel.editFast(session.id, start, end)
                editing = null
            },
            // Deleting lives in Edit, not as a trash icon on every row, and never for the running fast.
            onDelete = if (session.isActive) null else { { editing = null; deletingFast = session } },
        )
    }
    if (loggingFast) {
        LogFastDialog(
            selectedPlan = uiState.selectedPlan,
            onDismiss = { loggingFast = false },
            onSave = { planName, targetSeconds, start, end ->
                viewModel.addCompletedFast(planName, targetSeconds, start, end)
                loggingFast = false
            },
        )
    }
    if (loggingWeight) {
        LogWeightDialog(
            unit = unit,
            onDismiss = { loggingWeight = false },
            onSave = { weightKg, recordedAt ->
                viewModel.addWeight(weightKg, recordedAt)
                loggingWeight = false
            },
        )
    }
    deletingFast?.let { session ->
        ConfirmDialog(
            title = "Delete this fast?",
            text = "The ${hoursMinutes((session.durationMillis(System.currentTimeMillis()) / 60_000L).toInt())} fast from ${formatFriendlyDateTime(session.startEpochMillis)}. This cannot be undone.",
            confirmLabel = "Delete",
            onConfirm = {
                viewModel.deleteFast(session.id)
                deletingFast = null
            },
            onDismiss = { deletingFast = null },
        )
    }
    deletingWeight?.let { entry ->
        ConfirmDialog(
            title = "Delete this weight?",
            text = "${formatWeight(entry.weightKg, unit, 1)}, ${formatFriendlyDateTime(entry.recordedEpochMillis)}. This cannot be undone.",
            confirmLabel = "Delete",
            onConfirm = {
                viewModel.deleteWeight(entry.id)
                deletingWeight = null
            },
            onDismiss = { deletingWeight = null },
        )
    }
}

/** Newest week first: "THIS WEEK", "LAST WEEK", then "SEP 8 – 14", and "SEP 14 – 20, 2020" in another year. */
internal fun groupByWeek(sessions: List<FastSession>, zone: ZoneId, today: LocalDate = LocalDate.now(zone)): List<Triple<LocalDate, String, List<FastSession>>> {
    val thisMonday = today.with(DayOfWeek.MONDAY)
    return sessions
        .sortedByDescending { it.startEpochMillis }
        .groupBy { Instant.ofEpochMilli(it.startEpochMillis).atZone(zone).toLocalDate().with(DayOfWeek.MONDAY) }
        .map { (monday, weekSessions) ->
            val sunday = monday.plusDays(6)
            val label = when (monday) {
                thisMonday -> "THIS WEEK"
                thisMonday.minusWeeks(1) -> "LAST WEEK"
                else -> {
                    val end = if (sunday.month == monday.month) sunday.dayOfMonth.toString() else sunday.format(rangeDayFormatter)
                    val year = if (monday.year != today.year) ", ${monday.year}" else ""
                    "${monday.format(rangeDayFormatter)} – $end$year".uppercase()
                }
            }
            Triple(monday, label, weekSessions)
        }
}

/** Newest month first: "SEP", and "MAR 2020" in another year, since a weigh-in row shows only its day. */
internal fun groupWeightsByMonth(weights: List<WeightEntry>, zone: ZoneId, today: LocalDate = LocalDate.now(zone)): List<Triple<YearMonth, String, List<WeightEntry>>> =
    weights
        .sortedByDescending { it.recordedEpochMillis }
        .groupBy { YearMonth.from(Instant.ofEpochMilli(it.recordedEpochMillis).atZone(zone)) }
        .map { (month, entries) ->
            Triple(month, month.format(if (month.year == today.year) monthFormatter else monthYearFormatter).uppercase(), entries)
        }

@Composable
private fun DayStamp(epochMillis: Long, overline: String? = null, highlight: Boolean = false, mood: MoodState? = null) {
    val date = Instant.ofEpochMilli(epochMillis).atZone(ZoneId.systemDefault()).toLocalDate()
    Column(Modifier.width(46.dp)) {
        val weekday = @Composable {
            Text(
                overline ?: date.dayOfWeek.name.take(3),
                style = labelStyle.copy(fontSize = 10.sp, color = if (highlight) Palette.AccentText else Palette.Muted),
            )
        }
        if (mood == null) {
            weekday()
        } else {
            // The mood of the day this fast started, beside the weekday; nothing on a day with no entry.
            Row(verticalAlignment = Alignment.CenterVertically) {
                weekday()
                Spacer(Modifier.width(4.dp))
                LogMoodSquare(mood, date.toKotlinLocalDate())
            }
        }
        Text(
            date.dayOfMonth.toString(),
            fontFamily = Hanken,
            fontWeight = FontWeight.Light,
            fontSize = 26.sp,
            color = Palette.Ink,
            style = TextStyle(fontFeatureSettings = "tnum"),
        )
    }
}

@Composable
private fun FastLogRow(session: FastSession, now: Long, onEdit: () -> Unit, mood: MoodState?) {
    val duration = session.durationMillis(now)
    val goalMet = duration / 1_000L >= session.targetSeconds
    val end = session.endEpochMillis
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = "Edit fast", onClick = onEdit)
            .padding(vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DayStamp(session.startEpochMillis, overline = if (session.isActive) "NOW" else null, highlight = session.isActive, mood = mood)
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    hoursMinutes((duration / 60_000L).toInt()),
                    fontFamily = Hanken,
                    fontSize = 21.sp,
                    color = Palette.Ink,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                )
                if (goalMet) {
                    Spacer(Modifier.width(7.dp))
                    // The same orange dot as the wordmark marks a fast that reached its goal.
                    Box(
                        Modifier
                            .size(6.dp)
                            .clip(CircleShape)
                            .background(Palette.Accent),
                    )
                }
                Spacer(Modifier.width(10.dp))
                FitText(displayPlanName(session.planName), labelStyle)
            }
            Spacer(Modifier.height(5.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                PhaseTicks(reached = FastingPhases.indexForElapsed(duration), active = session.isActive)
                Spacer(Modifier.width(10.dp))
                FitText(
                    "${clock(session.startEpochMillis)} → ${end?.let(::clock) ?: "now"}",
                    smallStyle,
                    Modifier.weight(1f),
                )
            }
        }
    }
}

/** The MOOD list's day column: these phase ticks for the longest fast that started that day, if one did. */
@Composable
internal fun rememberFastTicks(sessions: List<FastSession>): @Composable (kotlinx.datetime.LocalDate) -> Unit {
    val byDay = remember(sessions) {
        val zone = ZoneId.systemDefault()
        val now = System.currentTimeMillis()
        sessions.groupBy { Instant.ofEpochMilli(it.startEpochMillis).atZone(zone).toLocalDate().toKotlinLocalDate() }
            .mapValues { (_, started) -> started.maxBy { it.durationMillis(now) } }
    }
    return { date ->
        byDay[date]?.let { session ->
            Spacer(Modifier.height(4.dp))
            PhaseTicks(reached = FastingPhases.indexForElapsed(session.durationMillis(System.currentTimeMillis())), active = session.isActive)
        }
    }
}

/** Five tiny boxes: the phases this fast reached, like a miniature of the Today screen. */
@Composable
private fun PhaseTicks(reached: Int, active: Boolean) {
    Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        repeat(FastingPhases.all.size) { index ->
            Box(
                Modifier
                    .size(width = 11.dp, height = 5.dp)
                    .clip(RoundedCornerShape(1.dp))
                    .background(
                        when {
                            active && index == reached -> Palette.Accent
                            index <= reached -> Palette.Button
                            else -> Palette.Pending
                        },
                    ),
            )
        }
    }
}

@Composable
private fun WeightLogRow(entry: WeightEntry, previous: WeightEntry?, unit: WeightUnit, onDelete: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DayStamp(entry.recordedEpochMillis)
        Spacer(Modifier.width(10.dp))
        Text(
            formatWeight(entry.weightKg, unit, 1),
            fontFamily = Hanken,
            fontSize = 21.sp,
            color = Palette.Ink,
            style = TextStyle(fontFeatureSettings = "tnum"),
        )
        Spacer(Modifier.width(10.dp))
        val delta = previous?.let { entry.weightKg - it.weightKg }
        FitText(
            when {
                delta == null -> ""
                abs(delta) < 0.05 -> "no change"
                delta < 0 -> "↓ ${formatWeight(-delta, unit, 1)}"
                else -> "↑ ${formatWeight(delta, unit, 1)}"
            },
            smallStyle,
            Modifier.weight(1f),
        )
        // Muted, not the pale Completed: that was 1.8:1 on the page, and the tap is 48 dp.
        IconButton(onClick = onDelete, modifier = Modifier.size(48.dp)) {
            Icon(Icons.Outlined.Delete, contentDescription = "Delete weight", tint = Palette.Muted, modifier = Modifier.size(20.dp))
        }
    }
}

// ---------------------------------------------------------------- Trends

@Composable
internal fun TrendsScreen(uiState: MyFastingAppUiState, viewModel: MyFastingAppViewModel) {
    var period by rememberSaveable { mutableStateOf(TrendPeriod.Week) }
    var loggingFast by remember { mutableStateOf(false) }
    var loggingWeight by remember { mutableStateOf(false) }
    val zone = ZoneId.systemDefault()
    val unit = uiState.settings.weightUnit
    val completed = remember(uiState.sessions, period) { uiState.sessions.completedInPeriod(period, zone) }
    val buckets = remember(uiState.sessions, period) { fastTrendBuckets(uiState.sessions, period, zone) }
    val averageMinutes = completed.takeIf { it.isNotEmpty() }
        ?.map { it.durationMillis(it.endEpochMillis ?: it.startEpochMillis) / 60_000L }
        ?.average()?.toInt()
    val goalsMet = completed.count { it.durationMillis(it.endEpochMillis ?: it.startEpochMillis) / 1_000L >= it.targetSeconds }
    val periodWeights = remember(uiState.weights, period) { uiState.weights.filterInPeriod(period, zone) }
    val latest = periodWeights.maxByOrNull { it.recordedEpochMillis }
    val first = periodWeights.minByOrNull { it.recordedEpochMillis }
    val range = trendRangeLabel(period).uppercase()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
    ) {
        ScreenTitle("Trends")
        PeriodSwitch(period) { period = it }

        SectionLabel("FASTING", range)
        Rule()
        Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.Bottom) {
            BigNumber(averageMinutes?.let(::hoursMinutes) ?: "—")
            Spacer(Modifier.width(8.dp))
            Text("average", style = smallStyle.copy(fontSize = 14.sp), modifier = Modifier.padding(bottom = 7.dp))
        }
        if (completed.isNotEmpty()) {
            Text(
                "$goalsMet of ${completed.size} fasts reached the goal",
                style = smallStyle.copy(fontSize = 14.sp, color = Palette.Ink),
            )
        }
        Spacer(Modifier.height(14.dp))
        FastBars(buckets, goalHours = uiState.selectedPlan.fastingMinutes / 60.0)
        QuietAction("Log a past fast") { loggingFast = true }

        SectionLabel("WEIGHT", range)
        Rule()
        Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.Bottom) {
            BigNumber(latest?.let { formatWeight(it.weightKg, unit, 1) } ?: "—")
            Spacer(Modifier.weight(1f))
            val change = if (latest != null && first != null && latest != first) latest.weightKg - first.weightKg else null
            Text(
                change?.let { if (it < 0) "↓ ${formatWeight(-it, unit, 1)}" else "↑ ${formatWeight(it, unit, 1)}" } ?: "",
                style = smallStyle.copy(fontSize = 14.sp, color = Palette.Ink),
                modifier = Modifier.padding(bottom = 7.dp),
            )
        }
        Spacer(Modifier.height(14.dp))
        WeightLine(periodWeights, unit, uiState.settings.targetWeightKg, period)
        Spacer(Modifier.height(10.dp))
        Text(
            weightTrendSummary(WeightTrendCalculator.calculate(periodWeights, uiState.settings.targetWeightKg), uiState.settings.targetWeightKg, unit),
            style = smallStyle.copy(fontSize = 13.sp, lineHeight = 18.sp),
        )
        QuietAction("Log weight") { loggingWeight = true }
    }

    if (loggingFast) {
        LogFastDialog(
            selectedPlan = uiState.selectedPlan,
            onDismiss = { loggingFast = false },
            onSave = { planName, targetSeconds, start, end ->
                viewModel.addCompletedFast(planName, targetSeconds, start, end)
                loggingFast = false
            },
        )
    }
    if (loggingWeight) {
        LogWeightDialog(
            unit = unit,
            onDismiss = { loggingWeight = false },
            onSave = { weightKg, recordedAt ->
                viewModel.addWeight(weightKg, recordedAt)
                loggingWeight = false
            },
        )
    }
}

@Composable
private fun BigNumber(text: String) {
    Text(
        text,
        fontFamily = Hanken,
        fontWeight = FontWeight.Light,
        fontSize = 40.sp,
        lineHeight = 42.sp,
        color = Palette.Ink,
        style = TextStyle(fontFeatureSettings = "tnum"),
        maxLines = 1,
    )
}

/** WEEK · MONTH · YEAR as text tabs, matching the bottom tab bar. */
@Composable
private fun PeriodSwitch(selected: TrendPeriod, onSelect: (TrendPeriod) -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(22.dp)) {
        TrendPeriod.entries.forEach { period ->
            val isSelected = period == selected
            Column(
                modifier = Modifier
                    .clickable { onSelect(period) }
                    .padding(vertical = 6.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    period.label.uppercase(),
                    style = labelStyle.copy(
                        fontSize = 12.sp,
                        color = if (isSelected) Palette.Ink else Palette.Muted,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                    ),
                )
                Spacer(Modifier.height(5.dp))
                Box(
                    Modifier
                        .width(24.dp)
                        .height(2.dp)
                        .background(if (isSelected) Palette.Ink else androidx.compose.ui.graphics.Color.Transparent),
                )
            }
        }
    }
}

/**
 * The average fast per day, week or month. Bars that met the goal are solid slate, others pale; a dashed
 * orange line marks your plan's goal so the finish line is always in view.
 */
@Composable
private fun FastBars(buckets: List<FastTrendBucket>, goalHours: Double) {
    val measurer = rememberTextMeasurer()
    val maxHours = maxOf(buckets.maxOfOrNull { it.hours } ?: 0.0, goalHours, 1.0)
    val axisMax = ceil(maxHours / 6.0) * 6.0
    val goalLabel = TextStyle(fontFamily = Hanken, fontSize = 10.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.sp, color = Palette.AccentText)
    val axisLabel = TextStyle(fontFamily = Hanken, fontSize = 10.sp, color = Palette.Muted)
    Column {
        Canvas(
            Modifier
                .fillMaxWidth()
                .height(150.dp),
        ) {
            val top = 14.dp.toPx()
            val chartH = size.height - top
            fun y(hours: Double) = top + chartH - (hours / axisMax).toFloat() * chartH
            val slot = size.width / buckets.size
            val barW = minOf(18.dp.toPx(), slot * 0.56f)
            val radius = CornerRadius(2.dp.toPx())
            drawLine(Palette.Rule, Offset(0f, size.height), Offset(size.width, size.height), strokeWidth = 1.dp.toPx())
            val axis = measurer.measure("${axisMax.toInt()}h", axisLabel)
            drawText(axis, topLeft = Offset(0f, 0f))
            drawLine(Palette.Pending, Offset(axis.size.width + 6.dp.toPx(), top), Offset(size.width, top), strokeWidth = 1.dp.toPx())
            buckets.forEachIndexed { i, bucket ->
                val x = slot * i + (slot - barW) / 2f
                if (bucket.hours <= 0.0) {
                    drawRoundRect(Palette.Pending, Offset(x, size.height - 3.dp.toPx()), Size(barW, 3.dp.toPx()), radius)
                } else {
                    val barTop = y(bucket.hours)
                    drawRoundRect(
                        if (bucket.goalMet) Palette.Button else Palette.Completed,
                        Offset(x, barTop),
                        Size(barW, size.height - barTop),
                        radius,
                    )
                }
            }
            val gy = y(goalHours)
            drawLine(
                Palette.Accent,
                Offset(0f, gy),
                Offset(size.width, gy),
                strokeWidth = 1.5.dp.toPx(),
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 5.dp.toPx())),
                cap = StrokeCap.Round,
            )
            // In the band above the plot, beside the axis label, where no bar reaches: by the line it sat on the bars.
            val goal = measurer.measure("GOAL ${hoursMinutes((goalHours * 60).toInt())}", goalLabel)
            drawText(goal, topLeft = Offset(size.width - goal.size.width, 0f))
        }
        Spacer(Modifier.height(6.dp))
        Row(Modifier.fillMaxWidth()) {
            buckets.forEach { bucket ->
                Text(bucket.label, style = axisLabel.copy(textAlign = TextAlign.Center), maxLines = 1, modifier = Modifier.weight(1f))
            }
        }
    }
}

/** The weight line over the period with a soft fill beneath, the latest point in orange, and the target dashed. */
@Composable
private fun WeightLine(weights: List<WeightEntry>, unit: WeightUnit, targetKg: Double?, period: TrendPeriod) {
    val zone = ZoneId.systemDefault()
    val points = consolidatedWeightPoints(weights, period, zone)
    if (points.isEmpty()) {
        Text("No weights in this period.", style = smallStyle.copy(fontSize = 14.sp), modifier = Modifier.padding(vertical = 30.dp))
        return
    }
    val measurer = rememberTextMeasurer()
    val (startMillis, endMillis) = trendMillisRange(period, zone)
    val values = points.map { displayWeightValue(it.weightKg, unit) }
    val target = targetKg?.let { displayWeightValue(it, unit) }
    val lo = (values + listOfNotNull(target)).min() - 1.0
    val hi = (values + listOfNotNull(target)).max() + 1.0
    val axisLabel = TextStyle(fontFamily = Hanken, fontSize = 10.sp, color = Palette.Muted, fontFeatureSettings = "tnum")
    Column {
        Canvas(
            Modifier
                .fillMaxWidth()
                .height(150.dp),
        ) {
            val left = 34.dp.toPx()
            val top = 8.dp.toPx()
            val bottom = size.height - 8.dp.toPx()
            fun x(t: Long) = left + ((t - startMillis).toFloat() / (endMillis - startMillis).coerceAtLeast(1L)) * (size.width - left - 6.dp.toPx())
            fun y(v: Double) = bottom - ((v - lo) / (hi - lo)).toFloat() * (bottom - top)
            drawText(measurer.measure(formatWeightAxisValue(hi, unit), axisLabel), topLeft = Offset(0f, 0f))
            val loText = measurer.measure(formatWeightAxisValue(lo, unit), axisLabel)
            drawText(loText, topLeft = Offset(0f, size.height - loText.size.height))
            drawLine(Palette.Rule, Offset(left, size.height), Offset(size.width, size.height), strokeWidth = 1.dp.toPx())
            val offsets = points.mapIndexed { i, p -> Offset(x(p.epochMillis), y(values[i])) }
            target?.let {
                val ty = y(it)
                drawLine(
                    Palette.Accent,
                    Offset(left, ty),
                    Offset(size.width, ty),
                    strokeWidth = 1.5.dp.toPx(),
                    pathEffect = PathEffect.dashPathEffect(floatArrayOf(6.dp.toPx(), 5.dp.toPx())),
                )
            }
            if (offsets.size > 1) {
                val line = Path().apply {
                    moveTo(offsets.first().x, offsets.first().y)
                    offsets.drop(1).forEach { lineTo(it.x, it.y) }
                }
                val area = Path().apply {
                    addPath(line)
                    lineTo(offsets.last().x, size.height)
                    lineTo(offsets.first().x, size.height)
                    close()
                }
                drawPath(area, Brush.verticalGradient(listOf(Palette.Completed.copy(alpha = 0.35f), Palette.Completed.copy(alpha = 0f)), startY = top, endY = size.height))
                drawPath(line, Palette.Ink, style = Stroke(width = 2.dp.toPx(), cap = StrokeCap.Round))
            }
            offsets.dropLast(1).forEach { drawCircle(Palette.Ink, radius = 2.5.dp.toPx(), center = it) }
            drawCircle(Palette.Background, radius = 6.dp.toPx(), center = offsets.last())
            drawCircle(Palette.Accent, radius = 4.dp.toPx(), center = offsets.last())
        }
        Spacer(Modifier.height(6.dp))
        Row(Modifier.fillMaxWidth().padding(start = 34.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            trendXAxisLabels(period, zone).forEach { Text(it, style = axisLabel) }
        }
    }
}

// ---------------------------------------------------------------- Plan sheet (opened from YOUR PLAN on Today)

private val planNotes = mapOf(
    "13_11" to "A gentle start: overnight plus a later breakfast.",
    "16_8" to "The classic. Skip breakfast or an early dinner.",
    "18_6" to "More time in the fat switch.",
    "20_4" to "A short eating window.",
    "omad" to "One meal a day.",
    "24h" to "A full day, dinner to dinner.",
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun PlanSheet(uiState: MyFastingAppUiState, viewModel: MyFastingAppViewModel, onDismiss: () -> Unit) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState, containerColor = Palette.Background) {
        // After a pick, slide the sheet away, then drop it.
        PlanList(uiState, viewModel, onPlanChosen = { scope.launch { sheetState.hide() }.invokeOnCompletion { onDismiss() } })
    }
}

@Composable
private fun PlanList(uiState: MyFastingAppUiState, viewModel: MyFastingAppViewModel, onPlanChosen: () -> Unit) {
    val selectedId = uiState.settings.defaultPlanId
    var customMinutes by remember(uiState.settings.customFastingMinutes) { mutableStateOf(uiState.settings.customFastingMinutes) }
    val scroll = rememberScrollState()
    // Custom is last and below the fold: scroll down to it, so the sheet shows which plan you're on.
    LaunchedEffect(Unit) {
        if (selectedId == org.myfastingapp.app.domain.FastPlans.CUSTOM_ID) {
            snapshotFlow { scroll.maxValue }.first { it > 0 }
            scroll.animateScrollTo(scroll.maxValue)
        }
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(scroll)
            .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
    ) {
        ScreenTitle("Your plan")
        Text(
            if (uiState.activeSession != null) "This switches the fast you're on now." else "Pick the fast you're doing next.",
            style = smallStyle.copy(fontSize = 14.sp),
        )
        Spacer(Modifier.height(14.dp))
        Rule()
        org.myfastingapp.app.domain.FastPlans.builtIns.forEach { plan ->
            PlanRow(
                name = displayPlanName(plan.name),
                detail = "${hoursMinutes(plan.fastingMinutes)} fast" + (plan.eatingMinutes?.let { " · ${hoursMinutes(it)} eating" } ?: ""),
                note = planNotes[plan.id].orEmpty(),
                selected = plan.id == selectedId,
                onClick = {
                    viewModel.selectPlan(plan.id)
                    onPlanChosen()
                },
            )
            Rule()
        }
        // Custom: pick any length in 30-minute steps.
        val customSelected = selectedId == org.myfastingapp.app.domain.FastPlans.CUSTOM_ID
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SelectionDot(customSelected)
            Column(Modifier.weight(1f)) {
                Text("Custom", fontFamily = Hanken, fontSize = 22.sp, color = Palette.Ink)
                Text("${hoursMinutes(customMinutes)} fast", style = smallStyle.copy(fontSize = 13.sp))
            }
            // No shorter than the 10 hours a fast needs to be saved.
            StepButton("−") { customMinutes = (customMinutes - 30).coerceAtLeast((MIN_SAVED_FAST_MILLIS / 60_000L).toInt()) }
            Text(
                hoursMinutes(customMinutes),
                fontFamily = Hanken,
                fontSize = 17.sp,
                color = Palette.Ink,
                textAlign = TextAlign.Center,
                style = TextStyle(fontFeatureSettings = "tnum"),
                modifier = Modifier.width(62.dp),
            )
            StepButton("+") { customMinutes = (customMinutes + 30).coerceAtMost(7 * 24 * 60) }
        }
        QuietAction("Use custom") {
            viewModel.setCustomPlan(customMinutes)
            onPlanChosen()
        }
    }
}

@Composable
private fun SelectionDot(selected: Boolean) {
    Box(Modifier.width(26.dp)) {
        if (selected) {
            Box(
                Modifier
                    .size(8.dp)
                    .clip(CircleShape)
                    .background(Palette.Accent),
            )
        }
    }
}

@Composable
private fun PlanRow(name: String, detail: String, note: String, selected: Boolean, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        SelectionDot(selected)
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.Bottom) {
                Text(
                    name,
                    fontFamily = Hanken,
                    fontSize = 22.sp,
                    fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                    color = Palette.Ink,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                )
                Spacer(Modifier.width(10.dp))
                FitText(detail, smallStyle.copy(fontSize = 13.sp), Modifier.padding(bottom = 3.dp))
            }
            Spacer(Modifier.height(4.dp))
            Text(note, style = smallStyle.copy(fontSize = 13.sp, color = Palette.Ink), maxLines = 2)
        }
    }
}

@Composable
private fun StepButton(label: String, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .size(40.dp)
            .clip(CircleShape)
            .clickable(onClick = onClick)
            .background(Palette.Surface),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, fontFamily = Hanken, fontSize = 20.sp, color = Palette.Ink)
    }
}
