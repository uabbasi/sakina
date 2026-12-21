package org.myfastingapp.app.ui

import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import io.abbasi.daybook.ui.StillDialog
import org.myfastingapp.app.domain.displayPlanName
import org.myfastingapp.app.domain.UserStateError
import org.myfastingapp.app.domain.userMessage
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import android.widget.NumberPicker
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawn
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.app.NotificationManagerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.myfastingapp.app.data.exportRuneTransfer
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.MoodViewModel
import org.myfastingapp.app.BuildConfig
import io.abbasi.daybook.mood.moodAllowed
import io.abbasi.daybook.mood.ui.GoalsScreen
import io.abbasi.daybook.mood.ui.IconNotice
import io.abbasi.daybook.mood.ui.MoodSettingsCard
import io.abbasi.daybook.mood.ui.MoodSheet
import io.abbasi.daybook.mood.ui.MoodSheetHost
import io.abbasi.daybook.mood.ui.MoodTab
import io.abbasi.daybook.mood.ui.rememberMoodSheets
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.datetime.toJavaLocalDate
import kotlinx.datetime.toKotlinLocalDate
import org.myfastingapp.app.R
import org.myfastingapp.app.backup.AutoBackupWorker
import org.myfastingapp.app.backup.BackupCodec
import org.myfastingapp.app.backup.CloudBackup
import org.myfastingapp.app.backup.CloudConnect
import org.myfastingapp.app.backup.unsentLine
import org.myfastingapp.app.backup.cloudBackup
import org.myfastingapp.app.domain.FastPlan
import org.myfastingapp.app.domain.FastPlans
import org.myfastingapp.app.domain.FastSession
import org.myfastingapp.app.domain.MAX_WEIGHT_KG
import org.myfastingapp.app.domain.MIN_WEIGHT_KG
import org.myfastingapp.app.domain.FastingSchedule
import org.myfastingapp.app.domain.MIN_SAVED_FAST_MILLIS
import org.myfastingapp.app.domain.TimerMath
import org.myfastingapp.app.domain.WeightEntry
import org.myfastingapp.app.domain.WeightTrend
import org.myfastingapp.app.domain.WeightUnit
import org.myfastingapp.app.domain.kgToLb
import org.myfastingapp.app.domain.lbToKg
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.YearMonth
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * The app. Mood shows only on the owner's installs (MOOD_SPEC decision 4): the .dev build ([isDevBuild]), or a release
 * install whose home-server login ([backupLogin]: "" before a first backup) is the owner's. [moodTap] is the mood
 * widget's tap, the sheet to open over the MOOD tab; it's cleared once handled. [openOnMood]: a widget tap started this
 * launch, so the first frame is the MOOD tab rather than Today drawn once for nothing.
 */
@Composable
fun MyFastingApp(
    viewModel: MyFastingAppViewModel,
    moodViewModel: MoodViewModel,
    isDevBuild: Boolean,
    backupLogin: Flow<String>,
    moodTap: MutableStateFlow<MoodSheet?>? = null,
    openOnMood: Boolean = false,
    ownerLogin: String = BuildConfig.DAYBOOK_OWNER_LOGIN,
) {
    val uiState by viewModel.uiState.collectAsStateWithLifecycle()
    val snackbarHostState = remember { SnackbarHostState() }
    val scope = rememberCoroutineScope()
    val lifecycleOwner = LocalLifecycleOwner.current
    var selectedTab by rememberSaveable { mutableStateOf(if (openOnMood) AppTab.Mood else AppTab.Timer) }
    val backupState by viewModel.backupState.collectAsStateWithLifecycle()
    val installId by viewModel.installId.collectAsStateWithLifecycle()
    val restore by viewModel.restore.collectAsStateWithLifecycle()
    // The login is null until read, so the MOOD tab can't appear a few frames after launch.
    val login by backupLogin.collectAsStateWithLifecycle(initialValue = null)
    val moodAllowed = login?.let { moodAllowed(it.ifEmpty { null }, isDevBuild, ownerLogin) } == true
    val mood = if (moodAllowed) moodViewModel.state.collectAsStateWithLifecycle().value else null
    val moodSheets = rememberMoodSheets()
    var moodReselect by remember { mutableIntStateOf(0) }
    val tap = moodTap?.collectAsStateWithLifecycle()?.value

    LaunchedEffect(viewModel, lifecycleOwner) {
        lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            viewModel.messages.collect { snackbarHostState.showSnackbar(it) }
        }
    }

    BackHandler(enabled = selectedTab != AppTab.Timer) { selectedTab = if (selectedTab == AppTab.Goals) AppTab.Settings else AppTab.Timer }

    // Until the first real data arrives the window's mist background shows; drawing defaults first would make
    // Today jump (the schedule line, the plan's boxes, the button label) a few frames after launch.
    // Mood's state is there once its settings are read; its entries may still be loading (MoodState.loaded).
    if (!uiState.loaded || login == null || (moodAllowed && mood == null)) return
    ReportDrawn() // "Fully drawn" in logcat: the cold-start time to a usable Today
    // With mood off, nothing about mood shows anywhere.
    val moodOn = mood?.takeIf { it.prefs.enabled }
    // The widget's sheet opens once mood's definitions are read (a new entry), or its entries too (today's entries),
    // without waiting for them otherwise, to stay under 1 s from a cold tap (MOOD_SPEC §3.2). Without mood, it's dropped.
    if (tap != null && (moodOn == null || moodOn.moods.isNotEmpty() && (tap is MoodSheet.New || moodOn.loaded))) {
        LaunchedEffect(tap) {
            if (moodOn != null) {
                selectedTab = AppTab.Mood
                moodSheets.show(tap)
            } else if (selectedTab == AppTab.Mood) {
                selectedTab = AppTab.Timer // [openOnMood], where mood isn't shown after all
            }
            moodTap?.value = null
        }
    }
    val tab = when {
        moodOn != null -> selectedTab
        selectedTab == AppTab.Mood -> AppTab.Timer
        selectedTab == AppTab.Goals -> AppTab.Settings
        else -> selectedTab
    }
    MyFastingAppTheme {
        Scaffold(
            containerColor = Cream,
            bottomBar = {
                StillTabBar(selected = tab, showMood = moodOn != null, onSelect = {
                    if (it == AppTab.Mood && tab == AppTab.Mood) moodReselect++ // tapping MOOD again scrolls to the top
                    selectedTab = it
                })
            },
            // In line with the 22dp content edge, and on Today above the pinned button (54dp plus the 16dp under it),
            // so START FAST stays tappable while Undo is up.
            snackbarHost = {
                SnackbarHost(
                    snackbarHostState,
                    Modifier
                        .padding(horizontal = 10.dp)
                        .padding(bottom = if (tab == AppTab.Timer) 70.dp else 0.dp),
                )
            },
        ) { padding ->
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(Cream)
                    .paperGrain()
                    // Today's header is full bleed; it handles the status bar itself.
                    .padding(if (tab == AppTab.Timer) PaddingValues(bottom = padding.calculateBottomPadding()) else padding),
            ) {
                when (tab) {
                    AppTab.Timer -> TodayScreen(
                        uiState = uiState,
                        viewModel = viewModel,
                        backupNote = if (viewModel.homeBackupConfigured) unsentLine(backupState, installId, System.currentTimeMillis()) else null,
                        onOpenSettings = { selectedTab = AppTab.Settings },
                        mood = moodOn,
                        moodSheets = moodSheets,
                        onFastEnded = { message, undo ->
                            scope.launch {
                                val result = snackbarHostState.showSnackbar(message, actionLabel = "Undo", duration = SnackbarDuration.Long)
                                if (result == SnackbarResult.ActionPerformed) undo()
                            }
                        },
                    )
                    AppTab.Mood -> moodOn?.let { MoodTab(it, moodSheets, moodReselect, dayExtra = rememberFastTicks(uiState.sessions)) }
                    AppTab.Sakina -> SakinaScreen(uiState) { message ->
                        scope.launch { snackbarHostState.showSnackbar(message) }
                    }
                    AppTab.Trends -> TrendsScreen(uiState, viewModel)
                    AppTab.History -> LogScreen(uiState, viewModel, moodOn)
                    AppTab.Settings -> SettingsScreen(
                        uiState = uiState,
                        viewModel = viewModel,
                        moodPrefs = mood?.prefs,
                        moodViewModel = moodViewModel,
                        showMoodPrivacyLine = ownerLogin.isBlank() || login != ownerLogin,
                        activeGoals = mood?.activeGoals?.size ?: 0,
                        onOpenGoals = { selectedTab = AppTab.Goals },
                        showMessage = { message -> scope.launch { snackbarHostState.showSnackbar(message) } },
                        onBack = { selectedTab = AppTab.Timer },
                    )
                    AppTab.Goals -> moodOn?.let { GoalsScreen(it, moodViewModel, onBack = { selectedTab = AppTab.Settings }) }
                }
            }
        }
        restore?.let { offer ->
            RestoreSheet(offer, viewModel, showMessage = { message -> scope.launch { snackbarHostState.showSnackbar(message) } })
        }
        moodOn?.let { state ->
            MoodSheetHost(moodSheets, moodViewModel, state) { title, date, minute, onPicked, onDismiss ->
                MoodDateTimeWheels(title, date, minute, onPicked, onDismiss)
            }
        }
    }
}

/** The entry sheet's date line opens the same date and time wheels as a fast's. */
@Composable
private fun MoodDateTimeWheels(
    title: String,
    date: kotlinx.datetime.LocalDate,
    minuteOfDay: Int,
    onPicked: (kotlinx.datetime.LocalDate, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    val zone = ZoneId.systemDefault()
    DateTimeWheelSheet(
        title = title,
        epochMillis = date.toJavaLocalDate().atTime(minuteOfDay / 60, minuteOfDay % 60).atZone(zone).toInstant().toEpochMilli(),
        onDismiss = onDismiss,
        onPicked = { picked ->
            val at = Instant.ofEpochMilli(picked).atZone(zone)
            onPicked(at.toLocalDate().toKotlinLocalDate(), at.hour * 60 + at.minute)
        },
    )
}

@Composable
internal fun ConfirmDialog(
    title: String,
    text: String,
    confirmLabel: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    dismissLabel: String = "Cancel",
    /** Red (every delete) unless a section says Button color: [Palette.Button] makes it the primary action. */
    confirmColor: Color = Palette.Danger,
) {
    StillDialog(
        title = title,
        onDismiss = onDismiss,
        confirm = StillAction(confirmLabel, onConfirm, if (confirmColor == Palette.Button) StillButtonKind.Primary else StillButtonKind.Danger),
        dismiss = StillAction(dismissLabel, onDismiss, StillButtonKind.Quiet),
    ) {
        StillBody(text)
    }
}

/** A text field in Daybook's own look: a hairline box with square corners, not Material's rounded outline. */
@Composable
internal fun StillTextField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    keyboardType: KeyboardType = KeyboardType.Text,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        label = { Text(label) },
        keyboardOptions = KeyboardOptions(keyboardType = keyboardType),
        singleLine = true,
        shape = RoundedCornerShape(4.dp),
        modifier = modifier.fillMaxWidth(),
        colors = appTextFieldColors(),
    )
}

@Composable
internal fun LogFastDialog(
    selectedPlan: FastPlan,
    onDismiss: () -> Unit,
    onSave: (String, Long, Long, Long) -> Unit,
) {
    val now = remember { System.currentTimeMillis() }
    val defaultStart = now - selectedPlan.fastingMinutes * 60_000L
    var targetHours by remember { mutableStateOf((selectedPlan.fastingMinutes / 60.0).trimNumber()) }
    var startMillis by remember { mutableLongStateOf(defaultStart) }
    var endMillis by remember { mutableLongStateOf(now) }
    var error by remember { mutableStateOf<String?>(null) }

    StillDialog(
        title = "Log a past fast",
        onDismiss = onDismiss,
        confirm = StillAction("Save", {
            val target = targetHours.toDoubleOrNull()?.let { (it * 3_600.0).roundToInt().toLong() }
            when {
                endMillis <= startMillis || target == null -> error = "Use a valid time range and target."
                endMillis - startMillis < MIN_SAVED_FAST_MILLIS -> error = "Fasts under 10h aren't saved. Check the times."
                target > FastPlans.MAX_TARGET_SECONDS -> error = "Target can be at most 168 hours (7 days)."
                else -> onSave(planNameFor(target), target, startMillis, endMillis)
            }
        }),
    ) {
        StillTextField(
            value = targetHours,
            onValueChange = { targetHours = it.filter { char -> char.isDigit() || char == '.' }.take(5) },
            label = "Goal (hours)",
            keyboardType = KeyboardType.Decimal,
        )
        EditableDateTimeBlock("Started", startMillis) {
            startMillis = it
            error = null
        }
        EditableDateTimeBlock("Ended", endMillis) {
            endMillis = it
            error = null
        }
        error?.let { StillBody(it, ink = Palette.Danger) }
    }
}

/** The plan a logged fast was on, from its goal: a built-in plan of that length, else "Custom". */
internal fun planNameFor(targetSeconds: Long): String =
    FastPlans.builtIns.firstOrNull { it.fastingMinutes * 60L == targetSeconds }?.name ?: "Custom"

@Composable
internal fun EditFastDialog(session: FastSession, onDismiss: () -> Unit, onSave: (Long, Long) -> Unit, onDelete: (() -> Unit)? = null) {
    val targetSeconds = session.displayTargetSeconds()
    val plannedEnd = session.endEpochMillis ?: (session.startEpochMillis + targetSeconds * 1_000L)
    var startMillis by remember(session.id) { mutableLongStateOf(session.startEpochMillis) }
    var endMillis by remember(session.id) { mutableLongStateOf(plannedEnd) }
    var error by remember { mutableStateOf<String?>(null) }

    StillDialog(
        title = if (session.isActive) "Edit active fast" else "Edit fast",
        onDismiss = onDismiss,
        confirm = StillAction("Save", {
            val safeStart = startMillis.coerceAtMost(System.currentTimeMillis())
            startMillis = safeStart
            if (endMillis <= safeStart) {
                error = "End time must be after start time."
            } else {
                onSave(safeStart, endMillis)
            }
        }),
    ) {
        EditableDateTimeBlock(
            label = "Started",
            epochMillis = startMillis,
            onEpochChange = { pickedMillis ->
                val safeStart = pickedMillis.coerceAtMost(System.currentTimeMillis())
                startMillis = safeStart
                if (session.isActive) {
                    endMillis = safeStart + targetSeconds * 1_000L
                }
                error = null
            },
        )
        if (session.isActive) {
            // A running fast's end is set by its plan, so only the start is editable.
            StillBody("Goal at ${clock(endMillis)}, on your ${displayPlanName(session.planName)} plan")
        } else {
            EditableDateTimeBlock(
                label = "Ended",
                epochMillis = endMillis,
                onEpochChange = {
                    endMillis = it
                    error = null
                },
            )
            StillBody("Duration ${hoursMinutes(((endMillis - startMillis).coerceAtLeast(0L) / 60_000L).toInt())}")
        }
        error?.let { StillBody(it, ink = Palette.Danger) }
        // A finished fast can be deleted from here; the running one can't: ending it takes the hold on Today.
        if (onDelete != null) {
            StillButton("Delete this fast", onDelete, Modifier.fillMaxWidth(), StillButtonKind.Secondary, ink = Palette.Danger)
        }
    }
}

@Composable
private fun EditableDateTimeBlock(
    label: String,
    epochMillis: Long,
    onEpochChange: (Long) -> Unit,
) {
    var pickingDateTime by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(4.dp)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .clip(shape)
            .background(Palette.Surface)
            .border(1.dp, Palette.Rule, shape)
            .clickable(onClickLabel = "Change $label") { pickingDateTime = true }
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(3.dp), modifier = Modifier.weight(1f)) {
            Text(label.uppercase(), style = TextStyle(fontFamily = Hanken, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.4.sp, color = Palette.Muted))
            Text(formatFriendlyDateTime(epochMillis), style = TextStyle(fontFamily = Hanken, fontSize = 17.sp, color = Palette.Ink, fontFeatureSettings = "tnum"))
        }
        Icon(Icons.Outlined.Edit, contentDescription = null, tint = Palette.Muted, modifier = Modifier.size(20.dp))
    }

    if (pickingDateTime) {
        DateTimeWheelSheet(
            title = label,
            epochMillis = epochMillis,
            onDismiss = { pickingDateTime = false },
            onPicked = {
                onEpochChange(it)
                pickingDateTime = false
            },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DateTimeWheelSheet(
    title: String,
    epochMillis: Long,
    onDismiss: () -> Unit,
    onPicked: (Long) -> Unit,
    showDate: Boolean = true,
) {
    val zone = ZoneId.systemDefault()
    val initial = remember(epochMillis) { Instant.ofEpochMilli(epochMillis).atZone(zone) }
    val dates = remember(epochMillis) {
        val selectedDate = initial.toLocalDate()
        // Back 60 days and on to today, never past it: a fast or a weigh-in can't have happened tomorrow.
        val toToday = java.time.temporal.ChronoUnit.DAYS.between(selectedDate, LocalDate.now(zone)).coerceAtLeast(0L)
        (-60L..toToday).map { selectedDate.plusDays(it) }
    }
    val dateLabels = remember(dates) { dateWheelLabels(dates, LocalDate.now(zone)) }
    var selectedDateIndex by remember(epochMillis) { mutableStateOf(60) }
    var selectedHour by remember(epochMillis) { mutableStateOf(hour12(initial.hour)) }
    var selectedMinute by remember(epochMillis) { mutableStateOf(initial.minute) }
    var selectedPeriod by remember(epochMillis) { mutableStateOf(if (initial.hour < 12) 0 else 1) }
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    val pickedMillis = remember(selectedDateIndex, selectedHour, selectedMinute, selectedPeriod, epochMillis) {
        val hour24 = hour24(selectedHour, selectedPeriod)
        dates[selectedDateIndex]
            .atTime(hour24, selectedMinute, initial.second, initial.nano)
            .atZone(zone)
            .toInstant()
            .toEpochMilli()
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = Palette.Background,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(title, fontFamily = Hanken, fontWeight = FontWeight.Light, fontSize = 28.sp, color = Palette.Ink)
                IconButton(onClick = onDismiss, modifier = Modifier.size(48.dp)) {
                    Icon(Icons.Outlined.Close, contentDescription = "Close", tint = Palette.Muted)
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (showDate) {
                    WheelPicker(
                        values = dateLabels,
                        selectedIndex = selectedDateIndex,
                        onSelected = { selectedDateIndex = it },
                        modifier = Modifier.weight(1.7f),
                    )
                }
                WheelPicker(
                    values = HOURS_12,
                    selectedIndex = selectedHour - 1,
                    onSelected = { selectedHour = it + 1 },
                    modifier = Modifier.weight(0.8f),
                )
                WheelPicker(
                    values = MINUTES,
                    selectedIndex = selectedMinute,
                    onSelected = { selectedMinute = it },
                    modifier = Modifier.weight(0.8f),
                )
                WheelPicker(
                    values = AM_PM,
                    selectedIndex = selectedPeriod,
                    onSelected = { selectedPeriod = it },
                    modifier = Modifier.weight(0.8f),
                )
            }
            StillButton("Update", { onPicked(pickedMillis) }, Modifier.fillMaxWidth(), height = 54.dp)
        }
    }
}

@Composable
private fun WheelPicker(
    values: Array<String>,
    selectedIndex: Int,
    onSelected: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    AndroidView(
        modifier = modifier.height(118.dp),
        factory = { context ->
            NumberPicker(context).apply {
                descendantFocusability = NumberPicker.FOCUS_BLOCK_DESCENDANTS
                wrapSelectorWheel = true
                setSelectionDividerHeight((1.5f * context.resources.displayMetrics.density).roundToInt())
                setTextColor(Ink.toArgb())
            }
        },
        update = { picker ->
            picker.displayedValues = null
            picker.minValue = 0
            picker.maxValue = values.lastIndex
            picker.displayedValues = values
            picker.value = selectedIndex.coerceIn(0, values.lastIndex)
            picker.setTextColor(Ink.toArgb())
            picker.setOnValueChangedListener { _, _, newValue -> onSelected(newValue) }
        },
    )
}

private fun dateWheelLabels(dates: List<LocalDate>, today: LocalDate): Array<String> {
    return dates.map { date ->
        when (date) {
            today.minusDays(1) -> "Yesterday"
            today -> "Today"
            today.plusDays(1) -> "Tomorrow"
            else -> date.format(wheelDateFormatter)
        }
    }.toTypedArray()
}

private fun hour12(hour: Int): Int {
    val hourMod = hour % 12
    return if (hourMod == 0) 12 else hourMod
}

private fun hour24(hour12: Int, periodIndex: Int): Int {
    return when {
        periodIndex == 0 && hour12 == 12 -> 0
        periodIndex == 0 -> hour12
        hour12 == 12 -> 12
        else -> hour12 + 12
    }
}

@Composable
internal fun LogWeightDialog(
    unit: WeightUnit,
    onDismiss: () -> Unit,
    onSave: (Double, Long) -> Unit,
) {
    val now = remember { System.currentTimeMillis() }
    var weightText by remember { mutableStateOf("") }
    var recordedMillis by remember { mutableLongStateOf(now) }
    var error by remember { mutableStateOf<String?>(null) }

    StillDialog(
        title = "Log weight",
        onDismiss = onDismiss,
        confirm = StillAction("Save", {
            val value = weightText.toDoubleOrNull()
            val kg = value?.let { inputWeightToKg(it, unit) }
            when {
                kg == null -> error = "Enter a valid weight."
                kg !in MIN_WEIGHT_KG..MAX_WEIGHT_KG ->
                    error = "Enter a weight between ${formatWeight(MIN_WEIGHT_KG, unit, 0)} and ${formatWeight(MAX_WEIGHT_KG, unit, 0)}."
                else -> onSave(kg, recordedMillis)
            }
        }),
    ) {
        StillTextField(
            value = weightText,
            onValueChange = { value -> weightText = value.filter { it.isDigit() || it == '.' }.take(6) },
            label = "Weight (${unit.label})",
            keyboardType = KeyboardType.Decimal,
        )
        EditableDateTimeBlock("Logged at", recordedMillis) {
            recordedMillis = it
            error = null
        }
        error?.let { StillBody(it, ink = Palette.Danger) }
    }
}

@Composable
private fun SettingsScreen(
    uiState: MyFastingAppUiState,
    viewModel: MyFastingAppViewModel,
    /** Null where mood may not show (family installs). */
    moodPrefs: MoodPrefs?,
    moodViewModel: MoodViewModel,
    showMoodPrivacyLine: Boolean,
    activeGoals: Int,
    onOpenGoals: () -> Unit,
    showMessage: (String) -> Unit,
    onBack: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var targetText by rememberSaveable(uiState.settings.weightUnit, uiState.settings.targetWeightKg) {
        mutableStateOf(uiState.settings.targetWeightKg?.let { displayWeightValue(it, uiState.settings.weightUnit).trimNumber() } ?: "")
    }
    var deleteStep by remember { mutableStateOf(0) }
    var pendingImport by remember { mutableStateOf<String?>(null) }
    val exportJsonLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) {
            scope.launch {
                runCatching { context.writeText(uri, viewModel.exportJson()) }
                    .onSuccess { showMessage("Backup file saved.") }
                    .onFailure { showMessage(it.userMessage("Could not save the file.")) }
            }
        }
    }
    val runeLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null && moodPrefs != null) {
            scope.launch {
                runCatching {
                    val copy = context.exportRuneTransfer()
                    withContext(Dispatchers.IO) { context.writeText(uri, copy) }
                }.onSuccess { showMessage("Transfer saved. Review the file in Sakina Rune.") }
                    .onFailure { showMessage("Could not export a complete transfer. Keep Daybook installed and try again.") }
            }
        }
    }
    var autoBackupUri by remember { mutableStateOf(AutoBackupWorker.target(context)) }
    val autoBackupLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { uri ->
        if (uri != null) {
            scope.launch {
                runCatching { AutoBackupWorker.enable(context, uri) }
                    .onSuccess { showMessage("Saved. It will be rewritten daily.") }
                    .onFailure { showMessage(it.userMessage("Could not set up daily backup.")) }
                autoBackupUri = AutoBackupWorker.target(context)
            }
        }
    }
    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                runCatching { context.readText(uri) }
                    .onSuccess { pendingImport = it }
                    .onFailure { showMessage(it.userMessage("Could not open that file.")) }
            }
        }
    }

    val scroll = rememberScrollState()
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(scroll)
            .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
    ) {
        // Settings has no tab, so it says where it goes back to.
        Row(
            Modifier
                .padding(top = 8.dp)
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(4.dp))
                .clickable(onClickLabel = "Back to Today", onClick = onBack),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.AutoMirrored.Outlined.ArrowBack, contentDescription = null, tint = Palette.Muted, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text("TODAY", style = TextStyle(fontFamily = Hanken, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.4.sp, color = Palette.Muted))
        }
        ScreenTitle("Settings")
        // Edits here save right away; the sheet from Today saves on its button.
        SettingsSection(title = "Fasting schedule") {
            ScheduleEditor(uiState.settings.schedule, onChange = viewModel::setSchedule)
        }
        if (moodPrefs != null) {
            // Its switch, "Mood", is the section's first line.
            SettingsSection(title = null) {
                MoodSettingsCard(moodPrefs, moodViewModel, showMoodPrivacyLine, activeGoals, onOpenGoals, importRow = { DaylioHistoryRow(moodPrefs) })
            }
        }
        SettingsSection(title = "Assistant activity") { PhoneActivitySettings() }
        SettingsSection(title = "Home server") {
            HomeServerBackup(viewModel)
        }
        if (moodPrefs != null) {
            SettingsSection(title = "Move to Sakina Rune") {
                Text(
                    "Save an unencrypted copy of your journal, mood, tasks, plan, imported notes, finance, reading and news preferences. Choose a private location. Sign-ins, connected folders, private feeds and AI history stay here.",
                    color = Muted, style = MaterialTheme.typography.bodySmall,
                )
                StillButton("Save Rune transfer", { runeLauncher.launch("sakina-transfer-${LocalDate.now()}.json") }, Modifier.fillMaxWidth(), StillButtonKind.Secondary)
            }
        }
        SettingsSection(title = "Backup file") {
            val holds = if (moodPrefs != null) "fasts, weights, settings and mood" else "fasts, weights and settings"
            Text("One file with your $holds, to keep or to move to another phone.", color = Muted, style = MaterialTheme.typography.bodySmall)
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                StillButton("Save backup file", { exportJsonLauncher.launch("daybook-backup-${LocalDate.now()}.json") }, Modifier.weight(1f))
                StillButton("Restore from file", { importLauncher.launch(arrayOf("application/json", "text/*")) }, Modifier.weight(1f), StillButtonKind.Secondary)
            }
            if (cloudBackup == null) {
                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text("Daily file copy", color = Ink, fontWeight = FontWeight.SemiBold)
                        Text(
                            if (autoBackupUri != null) "On. Rewrites your chosen file daily" else "Off. Turn on, then pick where to save",
                            color = Muted,
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 2,
                        )
                    }
                    Switch(
                        checked = autoBackupUri != null,
                        onCheckedChange = { on ->
                            if (on) {
                                autoBackupLauncher.launch("daybook-backup.json")
                            } else {
                                AutoBackupWorker.disable(context)
                                autoBackupUri = null
                            }
                        },
                        colors = stillSwitchColors(),
                    )
                }
            }
        }
        cloudBackup?.let { drive ->
            SettingsSection(title = "Google Drive") {
                GoogleDriveRow(drive, showMessage)
            }
        }
        SettingsSection(title = "Weight") {
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                WeightUnit.entries.forEach { unit ->
                    val selected = uiState.settings.weightUnit == unit
                    StillButton(
                        unit.label.uppercase(),
                        { viewModel.setWeightUnit(unit) },
                        Modifier.weight(1f),
                        if (selected) StillButtonKind.Primary else StillButtonKind.Secondary,
                    )
                }
            }
            StillTextField(
                value = targetText,
                onValueChange = { targetText = it.filter { char -> char.isDigit() || char == '.' }.take(6) },
                label = "Target weight (${uiState.settings.weightUnit.label})",
                keyboardType = KeyboardType.Decimal,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                StillButton("Save target", {
                    val targetKg = targetText.toDoubleOrNull()?.let { inputWeightToKg(it, uiState.settings.weightUnit) }
                    viewModel.setTargetWeightKg(targetKg)
                }, Modifier.weight(1f))
                StillButton("Clear", {
                    targetText = ""
                    viewModel.setTargetWeightKg(null)
                }, Modifier.weight(1f), StillButtonKind.Quiet)
            }
        }
        SettingsSection(title = "Local data") {
            Text(stringResource(R.string.app_name) + " stores your data on this device.", color = Muted, style = MaterialTheme.typography.bodySmall)
            StillButton("Delete local data", { deleteStep = 1 }, Modifier.fillMaxWidth(), StillButtonKind.Danger)
        }
        // One quiet line at the very bottom; tapping it shows the license line in its place.
        var showingAbout by remember { mutableStateOf(false) }
        // The license line is longer; bring all of it up from under the tab bar.
        LaunchedEffect(showingAbout) {
            if (showingAbout) {
                withFrameMillis { } // after the longer text is laid out
                scroll.animateScrollTo(scroll.maxValue)
            }
        }
        Text(
            if (showingAbout) "Daybook is GPL-3.0 software based on MyFastingApp by Rohan Winsor. The source is available with the Daybook distribution." else "About Daybook",
            color = Muted,
            style = MaterialTheme.typography.bodySmall,
            textAlign = TextAlign.Center,
            modifier = Modifier
                .fillMaxWidth()
                .clickable { showingAbout = !showingAbout }
                .padding(vertical = 14.dp),
        )
        if (showingAbout) IconNotice(Modifier.padding(bottom = 14.dp))
    }

    pendingImport?.let { json ->
        // Tell the user before replacing anything if part of the backup will be left out.
        val decoded = remember(json) { runCatching { BackupCodec().decode(json) }.getOrNull() }
        val skipped = decoded?.skipped ?: 0
        val skippedNote = when (skipped) {
            0 -> ""
            1 -> " 1 entry in it can't be read and will be left out."
            else -> " $skipped entries in it can't be read and will be left out."
        }
        // Import leaves mood alone (Bring back is the way mood comes back), so a file with mood entries says so.
        val moodNote = if (decoded?.mood?.lists?.entries.isNullOrEmpty()) "" else " Mood stays as it is on this phone; the file's mood entries aren't restored here."
        ConfirmDialog(
            title = "Restore from this file?",
            text = "This replaces every fast, weight and setting on this phone with what's in the file.$skippedNote$moodNote",
            confirmLabel = "Replace",
            onConfirm = {
                viewModel.importJson(json)
                pendingImport = null
            },
            onDismiss = { pendingImport = null },
        )
    }
    if (deleteStep == 1) {
        // Mood entries are named only where mood can show: the owner's installs.
        val mood = if (moodPrefs != null) " mood entries," else ""
        ConfirmDialog(
            title = "Delete local data?",
            text = "Daybook backs up to the home server first, then erases fast history, weight logs,$mood targets and settings from this phone. You can restore them afterwards.",
            confirmLabel = "Continue",
            onConfirm = { deleteStep = 2 },
            onDismiss = { deleteStep = 0 },
        )
    }
    if (deleteStep == 2) {
        val driveNote = if (cloudBackup?.isConnected(context) == true) {
            " Your Google Drive backup keeps the old data only until the next daily backup replaces it."
        } else {
            ""
        }
        ConfirmDialog(
            title = "Are you absolutely sure?",
            text = "This starts now. To get this data back afterwards, tap Restore.$driveNote",
            confirmLabel = "Delete everything",
            onConfirm = {
                viewModel.deleteAllLocalData()
                deleteStep = 0
            },
            onDismiss = { deleteStep = 0 },
        )
    }
}

/** Connect, back up now, or disconnect Google Drive. */
@Composable
private fun GoogleDriveRow(drive: CloudBackup, showMessage: (String) -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var connected by remember { mutableStateOf(drive.isConnected(context)) }
    var lastBackup by remember { mutableStateOf(drive.lastBackupMillis(context)) }
    var busy by remember { mutableStateOf(false) }
    fun refresh() {
        connected = drive.isConnected(context)
        lastBackup = drive.lastBackupMillis(context)
        busy = false
    }
    val consentLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { result ->
        scope.launch {
            runCatching { drive.finishConnect(context, result.data) }
                .onSuccess { granted -> showMessage(if (granted) "Google Drive connected. Backed up." else "Google Drive was not connected.") }
                .onFailure { showMessage(it.userMessage("Google Drive was not connected.")) }
            refresh()
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(
            when {
                !connected -> "Back up daily to a Daybook folder in your Drive."
                lastBackup != null -> "${drive.destination} · last backup ${formatFriendlyDateTime(lastBackup!!)}"
                else -> "${drive.destination} · connected"
            },
            color = Muted,
            style = MaterialTheme.typography.bodySmall,
        )
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            StillButton(
                if (connected) "Back up now" else "Connect Google Drive",
                {
                    busy = true
                    scope.launch {
                        if (connected) {
                            drive.backupNow(context)
                                .onSuccess { showMessage("Backed up to Google Drive.") }
                                .onFailure { showMessage(it.userMessage("Backup failed.")) }
                            refresh()
                        } else {
                            runCatching { drive.connect(context) }
                                .onSuccess { step ->
                                    when (step) {
                                        is CloudConnect.NeedsConsent -> consentLauncher.launch(IntentSenderRequest.Builder(step.intentSender).build())
                                        CloudConnect.Connected -> showMessage("Google Drive connected. Backed up.")
                                    }
                                }
                                .onFailure { showMessage(it.userMessage("Google Drive was not connected.")) }
                            refresh()
                        }
                    }
                },
                Modifier.weight(1f),
                enabled = !busy,
            )
            if (connected) {
                StillButton("Disconnect", {
                    drive.disconnect(context)
                    refresh()
                }, Modifier.weight(1f), StillButtonKind.Quiet)
            }
        }
    }
}

/**
 * Usual start, days and the three nudge switches; every change goes straight to [onChange]. Until a start time is
 * picked the days and the two evening nudges stay hidden, so they can't be switched on before there is a time.
 */
@Composable
private fun ScheduleEditor(schedule: FastingSchedule, onChange: (FastingSchedule) -> Unit) {
    val context = LocalContext.current
    val zone = ZoneId.systemDefault()
    val locale = LocalConfiguration.current.locales[0]
    var pickingTime by remember { mutableStateOf(false) }
    // Re-read on resume, so coming back from system settings updates the line.
    val resumed = LocalLifecycleOwner.current.lifecycle.currentStateFlow.collectAsState().value
    val notificationsOn = remember(resumed) { NotificationManagerCompat.from(context).areNotificationsEnabled() }
    // Monday first, like THIS WEEK on Today.
    val week = DayOfWeek.entries

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClickLabel = if (schedule.isSet) "Change usual start" else "Set a time") { pickingTime = true }
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Usual start", color = Ink, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
            if (schedule.isSet) {
                Text(clockAt(schedule.startMinuteOfDay), color = Ink)
            } else {
                Text("Set a time", color = Palette.AccentText, fontWeight = FontWeight.Medium)
            }
        }
        if (schedule.isSet) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text("Days", color = Ink, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                Text(daysLabel(schedule.days, week, locale), color = Ink)
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                week.forEach { day ->
                    val on = day in schedule.days
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .height(48.dp)
                            .clip(RoundedCornerShape(24.dp))
                            .background(if (on) Palette.Button else Color.Transparent)
                            .border(1.dp, if (on) Palette.Button else Palette.Rule, RoundedCornerShape(24.dp))
                            .toggleable(value = on, role = Role.Checkbox) {
                                onChange(schedule.copy(days = if (on) schedule.days - day else schedule.days + day))
                            }
                            .semantics { contentDescription = day.getDisplayName(java.time.format.TextStyle.FULL, locale) },
                        contentAlignment = Alignment.Center,
                    ) {
                        FitText(
                            day.getDisplayName(java.time.format.TextStyle.NARROW, locale),
                            MaterialTheme.typography.labelLarge.copy(color = if (on) Color.White else Slate),
                            Modifier
                                .padding(horizontal = 2.dp)
                                .clearAndSetSemantics {},
                        )
                    }
                }
            }
            NudgeSwitch("Last meal soon", "30 min before you start", schedule.lastMealNudge) { onChange(schedule.copy(lastMealNudge = it)) }
            NudgeSwitch("Time to begin", "At your start time", schedule.beginNudge) { onChange(schedule.copy(beginNudge = it)) }
        }
        // Needs no start time, so it's there from the beginning.
        NudgeSwitch("Goal reached", "When you reach your goal", schedule.goalNudge) { onChange(schedule.copy(goalNudge = it)) }
        if (!notificationsOn) {
            Text(
                buildAnnotatedString {
                    append("Notifications are off for Daybook. ")
                    withStyle(SpanStyle(color = Palette.AccentText, fontWeight = FontWeight.SemiBold)) { append("Turn on") }
                },
                color = Muted,
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier
                    .clickable(onClickLabel = "Turn on notifications") {
                        context.startActivity(
                            Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
                        )
                    }
                    .padding(vertical = 4.dp),
            )
        }
    }

    if (pickingTime) {
        DateTimeWheelSheet(
            title = "Usual start time",
            epochMillis = LocalDate.now(zone).atTime(LocalTime.of(schedule.startMinuteOfDay / 60, schedule.startMinuteOfDay % 60))
                .atZone(zone).toInstant().toEpochMilli(),
            showDate = false,
            onDismiss = { pickingTime = false },
            onPicked = { picked ->
                val time = Instant.ofEpochMilli(picked).atZone(zone)
                onChange(schedule.copy(startMinuteOfDay = time.hour * 60 + time.minute, isSet = true))
                pickingTime = false
            },
        )
    }
}

@Composable
private fun NudgeSwitch(title: String, detail: String, checked: Boolean, onCheckedChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .toggleable(value = checked, role = Role.Switch, onValueChange = onCheckedChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, color = Ink, fontWeight = FontWeight.SemiBold)
            Text(detail, color = Muted, style = MaterialTheme.typography.bodySmall)
        }
        Switch(checked = checked, onCheckedChange = null, colors = stillSwitchColors())
    }
}

/** The schedule over Today, opened from its "Set a time" line. Saves on its button. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun ScheduleSheet(schedule: FastingSchedule, onSave: (FastingSchedule) -> Unit, onDismiss: () -> Unit) {
    // Start from what Save would store, so the usual start shows 8:00 PM rather than "Not set yet".
    var draft by remember { mutableStateOf(schedule.copy(isSet = true)) }
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    // Looks like the plan sheet, since both open from the top of Today.
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState, containerColor = Palette.Background) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
        ) {
            ScreenTitle("Fasting schedule")
            Text("Gentle nudges, only when it's time.", fontFamily = Hanken, fontSize = 14.sp, color = Palette.Muted)
            Spacer(Modifier.height(14.dp))
            Rule()
            Spacer(Modifier.height(12.dp))
            ScheduleEditor(draft, onChange = { draft = it })
            Spacer(Modifier.height(20.dp))
            StillButton("Save", {
                onSave(draft)
                scope.launch { sheetState.hide() }.invokeOnCompletion { onDismiss() }
            }, Modifier.fillMaxWidth(), height = 54.dp)
        }
    }
}

/** "Every day", "Weekdays", "Weekends", "No days", or the chosen days in [week] order: "Mon, Wed, Fri". */
internal fun daysLabel(days: Set<DayOfWeek>, week: List<DayOfWeek>, locale: Locale): String = when (days) {
    DayOfWeek.entries.toSet() -> "Every day"
    DayOfWeek.entries.take(5).toSet() -> "Weekdays"
    setOf(DayOfWeek.SATURDAY, DayOfWeek.SUNDAY) -> "Weekends"
    emptySet<DayOfWeek>() -> "No days"
    else -> week.filter { it in days }.joinToString(", ") { it.getDisplayName(java.time.format.TextStyle.SHORT, locale) }
}

@Composable
private fun stillSwitchColors() = SwitchDefaults.colors(
    checkedThumbColor = Color.White,
    checkedTrackColor = Brand,
    uncheckedThumbColor = Muted,
    uncheckedTrackColor = Palette.Pending,
    uncheckedBorderColor = Color.Transparent,
)

/** A section of Settings: a tracked-caps label over a hairline rule, then its rows. No cards, as on Log and Trends. */
@Composable
private fun SettingsSection(title: String?, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxWidth()) {
        if (title != null) {
            Text(
                title.uppercase(),
                style = TextStyle(fontFamily = Hanken, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.4.sp, color = Palette.Muted),
                modifier = Modifier.padding(top = 22.dp, bottom = 6.dp),
            )
        } else {
            Spacer(Modifier.height(22.dp))
        }
        Rule()
        Column(Modifier.padding(top = 14.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
    }
}

@Composable
private fun MyFastingAppTheme(content: @Composable () -> Unit) {
    val colors = lightColorScheme(
        primary = Brand,
        onPrimary = Color.White,
        primaryContainer = BrandTint,
        onPrimaryContainer = Wine,
        secondary = BrandSoft,
        onSecondary = Color.White,
        secondaryContainer = BrandTint,
        onSecondaryContainer = Wine,
        tertiary = BlueCard,
        onTertiary = Color.White,
        surface = Cream,
        surfaceContainer = Color.White,
        surfaceVariant = FieldSurface,
        background = Cream,
        onBackground = Ink,
        onSurface = Ink,
        onSurfaceVariant = Slate,
        outline = Border,
        outlineVariant = SubtleBorder,
        error = Color(0xFFB3261E),
        onError = Color.White,
        // Snackbars: ink, with an orange Undo.
        inverseSurface = Ink,
        inversePrimary = Palette.Accent,
    )
    MaterialTheme(colorScheme = colors, typography = stillTypography(), content = content)
}

@Composable
private fun appTextFieldColors() = OutlinedTextFieldDefaults.colors(
    focusedTextColor = Ink,
    unfocusedTextColor = Ink,
    focusedContainerColor = FieldSurface,
    unfocusedContainerColor = FieldSurface,
    disabledContainerColor = FieldSurface,
    cursorColor = Brand,
    focusedBorderColor = Brand,
    unfocusedBorderColor = Border,
    focusedLabelColor = Brand,
    unfocusedLabelColor = Slate,
    focusedPlaceholderColor = Muted,
    unfocusedPlaceholderColor = Muted,
    errorBorderColor = Color(0xFFB3261E),
    errorLabelColor = Color(0xFFB3261E),
)

// Settings is reached from the gear on the Today screen rather than the tab bar. The plan is picked from
// YOUR PLAN on Today. Tabs share the bar's width equally, so a fourth fits later.
private enum class AppTab(val label: String, val inTabBar: Boolean) {
    Timer("TODAY", true),
    Mood("MOOD", true),
    History("LOG", true),
    Trends("TRENDS", true),
    Sakina("SAKINA", true),
    Settings("SETTINGS", false),
    /** Settings → Mood → Goals; back goes to Settings. */
    Goals("GOALS", false),
}

@Composable
private fun StillTabBar(selected: AppTab, showMood: Boolean, onSelect: (AppTab) -> Unit) {
    Column(Modifier.background(Palette.Background).navigationBarsPadding()) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(Palette.Rule))
        Row(Modifier.fillMaxWidth().height(52.dp)) {
            AppTab.entries.filter { it.inTabBar && (it != AppTab.Mood || showMood) }.forEach { tab ->
                val isSelected = tab == selected
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clickable { onSelect(tab) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Text(
                        tab.label,
                        fontFamily = Hanken,
                        fontSize = 12.sp,
                        letterSpacing = 1.6.sp,
                        fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Normal,
                        color = if (isSelected) Palette.Ink else Palette.Muted,
                    )
                    Spacer(Modifier.height(6.dp))
                    Box(Modifier.width(44.dp).height(2.dp).background(if (isSelected) Palette.Ink else Color.Transparent))
                }
            }
        }
    }
}

internal enum class TrendPeriod(val label: String) {
    Week("Week"),
    Month("Month"),
    Year("Year"),
}

internal data class FastTrendBucket(
    val label: String,
    val hours: Double,
    val goalMet: Boolean,
)

internal data class WeightGraphPoint(
    val epochMillis: Long,
    val weightKg: Double,
)

private val friendlyFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM d, h:mm a")
private val friendlyYearFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM d, yyyy, h:mm a")
private val shortDateFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM d")
private val wheelDateFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("EEE, MMM d")
private val monthFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM")
private val monthYearFormatter: DateTimeFormatter = DateTimeFormatter.ofPattern("MMM yyyy")
private val HOURS_12 = Array(12) { (it + 1).toString() }
private val MINUTES = Array(60) { it.toString().padStart(2, '0') }
private val AM_PM = arrayOf("AM", "PM")

/**
 * The days a period covers. Week is this calendar week, Monday to Sunday, as Today and Log count weeks; Month is the
 * five calendar weeks its bars show; Year the twelve months to this one.
 */
private fun trendDateRange(
    period: TrendPeriod,
    zone: ZoneId = ZoneId.systemDefault(),
    today: LocalDate = LocalDate.now(zone),
): Pair<LocalDate, LocalDate> {
    val monday = today.with(DayOfWeek.MONDAY)
    return when (period) {
        TrendPeriod.Week -> monday to monday.plusDays(6L)
        TrendPeriod.Month -> monday.minusWeeks(4L) to monday.plusDays(6L)
        TrendPeriod.Year -> YearMonth.from(today).minusMonths(11L).atDay(1) to today
    }
}

internal fun trendMillisRange(
    period: TrendPeriod,
    zone: ZoneId = ZoneId.systemDefault(),
    today: LocalDate = LocalDate.now(zone),
): Pair<Long, Long> {
    val (start, end) = trendDateRange(period, zone, today)
    val startMillis = start.atStartOfDay(zone).toInstant().toEpochMilli()
    val endMillis = end.plusDays(1L).atStartOfDay(zone).toInstant().toEpochMilli() - 1L
    return startMillis to endMillis
}

internal fun trendRangeLabel(
    period: TrendPeriod,
    zone: ZoneId = ZoneId.systemDefault(),
    today: LocalDate = LocalDate.now(zone),
): String {
    val (start, end) = trendDateRange(period, zone, today)
    return when (period) {
        TrendPeriod.Year -> "${YearMonth.from(start).format(monthYearFormatter)} – ${YearMonth.from(end).format(monthYearFormatter)}"
        else -> "${start.format(shortDateFormatter)} – ${end.format(shortDateFormatter)}"
    }
}

internal fun trendXAxisLabels(period: TrendPeriod, zone: ZoneId, today: LocalDate = LocalDate.now(zone)): List<String> {
    val (start, end) = trendDateRange(period, zone, today)
    val mid = start.plusDays(((end.toEpochDay() - start.toEpochDay()) / 2L).coerceAtLeast(0L))
    return when (period) {
        TrendPeriod.Year -> listOf(
            YearMonth.from(start).format(monthFormatter),
            YearMonth.from(mid).format(monthFormatter),
            YearMonth.from(end).format(monthFormatter),
        )
        else -> listOf(start.format(shortDateFormatter), mid.format(shortDateFormatter), end.format(shortDateFormatter))
    }
}

internal fun List<FastSession>.completedInPeriod(
    period: TrendPeriod,
    zone: ZoneId,
    today: LocalDate = LocalDate.now(zone),
): List<FastSession> {
    val (start, end) = trendDateRange(period, zone, today)
    // A fast belongs to the day it started, as in Log and on Today.
    return filter { session ->
        if (session.endEpochMillis == null) return@filter false
        Instant.ofEpochMilli(session.startEpochMillis).atZone(zone).toLocalDate() in start..end
    }
}

internal fun List<WeightEntry>.filterInPeriod(period: TrendPeriod, zone: ZoneId): List<WeightEntry> {
    val (start, end) = trendDateRange(period, zone)
    return filter { entry ->
        val localDate = Instant.ofEpochMilli(entry.recordedEpochMillis).atZone(zone).toLocalDate()
        localDate in start..end
    }
}

internal fun consolidatedWeightPoints(weights: List<WeightEntry>, period: TrendPeriod, zone: ZoneId): List<WeightGraphPoint> {
    val grouped = when (period) {
        TrendPeriod.Week -> weights.groupBy { entry ->
            Instant.ofEpochMilli(entry.recordedEpochMillis).atZone(zone).toLocalDate()
        }
        TrendPeriod.Month -> weights.groupBy { entry ->
            val date = Instant.ofEpochMilli(entry.recordedEpochMillis).atZone(zone).toLocalDate()
            date.minusDays((date.dayOfWeek.value - 1).toLong())
        }
        TrendPeriod.Year -> weights.groupBy { entry ->
            YearMonth.from(Instant.ofEpochMilli(entry.recordedEpochMillis).atZone(zone)).atDay(1)
        }
    }
    return grouped.entries
        .map { (_, entries) ->
            WeightGraphPoint(
                epochMillis = entries.map { it.recordedEpochMillis }.average().toLong(),
                weightKg = entries.map { it.weightKg }.average(),
            )
        }
        .sortedBy { it.epochMillis }
}

internal fun fastTrendBuckets(
    sessions: List<FastSession>,
    period: TrendPeriod,
    zone: ZoneId = ZoneId.systemDefault(),
    today: LocalDate = LocalDate.now(zone),
): List<FastTrendBucket> {
    // Only finished fasts that started inside the chart, each dated once by its start: the buckets scan this short list.
    val completed = sessions.completedInPeriod(period, zone, today)
    val startDates = completed.associateWith { Instant.ofEpochMilli(it.startEpochMillis).atZone(zone).toLocalDate() }
    val monday = today.with(DayOfWeek.MONDAY)
    return when (period) {
        TrendPeriod.Week -> {
            (0..6).map { offset ->
                val day = monday.plusDays(offset.toLong())
                val bucketSessions = completed.filter { session -> startDates[session] == day }
                FastTrendBucket(
                    label = day.dayOfWeek.name.take(3).lowercase().replaceFirstChar { it.uppercase() },
                    hours = bucketSessions.averageFastHours(),
                    goalMet = bucketSessions.averageTargetMet(),
                )
            }
        }
        TrendPeriod.Month -> {
            (4 downTo 0).map { offset ->
                val start = monday.minusWeeks(offset.toLong())
                val end = start.plusDays(6L)
                val bucketSessions = completed.filter { session -> startDates.getValue(session) in start..end }
                FastTrendBucket(
                    label = start.format(shortDateFormatter),
                    hours = bucketSessions.averageFastHours(),
                    goalMet = bucketSessions.averageTargetMet(),
                )
            }
        }
        TrendPeriod.Year -> {
            val thisMonth = YearMonth.from(today)
            (11 downTo 0).mapIndexed { index, offset ->
                val month = thisMonth.minusMonths(offset.toLong())
                val bucketSessions = completed.filter { session -> YearMonth.from(startDates.getValue(session)) == month }
                FastTrendBucket(
                    label = if (index in setOf(0, 3, 6, 9, 11)) month.format(monthFormatter) else "",
                    hours = bucketSessions.averageFastHours(),
                    goalMet = bucketSessions.averageTargetMet(),
                )
            }
        }
    }
}

/** The average fast in a bucket, so a bar reads in the same unit as the headline average and the goal line. */
private fun List<FastSession>.averageFastHours(): Double {
    if (isEmpty()) return 0.0
    return sumOf { session -> session.durationMillis(session.endEpochMillis ?: session.startEpochMillis).toDouble() } / size / 3_600_000.0
}

/** Whether the bucket's average fast met its fasts' average target. */
private fun List<FastSession>.averageTargetMet(): Boolean {
    if (isEmpty()) return false
    return averageFastHours() * 3_600.0 >= sumOf { it.targetSeconds.toDouble() } / size
}

/** "Sep 28, 9:07 PM", or with the year when it isn't this year's: "Nov 30, 2023, 9:58 PM". */
internal fun formatFriendlyDateTime(
    epochMillis: Long,
    zone: ZoneId = ZoneId.systemDefault(),
    nowEpochMillis: Long = System.currentTimeMillis(),
): String {
    val at = Instant.ofEpochMilli(epochMillis).atZone(zone)
    val thisYear = at.year == Instant.ofEpochMilli(nowEpochMillis).atZone(zone).year
    return at.format(if (thisYear) friendlyFormatter else friendlyYearFormatter)
}

internal fun FastSession.displayTargetSeconds(): Long {
    return FastPlans.builtInById(planId)?.fastingMinutes?.times(60L) ?: targetSeconds
}

internal fun displayWeightValue(weightKg: Double, unit: WeightUnit): Double {
    return when (unit) {
        WeightUnit.KG -> weightKg
        WeightUnit.LB -> weightKg.kgToLb()
    }
}

private fun inputWeightToKg(value: Double, unit: WeightUnit): Double {
    return when (unit) {
        WeightUnit.KG -> value
        WeightUnit.LB -> value.lbToKg()
    }
}

internal fun formatWeight(weightKg: Double, unit: WeightUnit, decimals: Int): String {
    val value = displayWeightValue(weightKg, unit)
    val pattern = "%.${decimals}f"
    return "${pattern.format(value)} ${unit.label}"
}

internal fun formatWeightAxisValue(value: Double, unit: WeightUnit): String {
    val rounded = if (unit == WeightUnit.KG) "%.1f".format(value) else value.roundToInt().toString()
    return "$rounded ${unit.label}"
}

private const val MIN_PACE_DAYS = 14.0

internal fun weightTrendSummary(trend: WeightTrend, targetWeightKg: Double?, unit: WeightUnit): String {
    if (!trend.hasEnoughData) return "Log at least two weights to see a trend."
    val change = formatWeight(kotlin.math.abs(trend.changeKg), unit, 1)
    val changeSentence = when {
        trend.changeKg < -0.05 -> "You have lost $change."
        trend.changeKg > 0.05 -> "You have gained $change."
        else -> "Your weight has held steady."
    }
    // A week or so of weigh-ins makes a noisy pace, so the pace and the date it predicts wait for two weeks.
    if (trend.spanDays < MIN_PACE_DAYS) return changeSentence
    val pace = formatWeight(kotlin.math.abs(trend.slopeKgPerDay) * 7.0, unit, 1)
    val target = targetWeightKg?.let { formatWeight(it, unit, 1) }
    val targetSentence = when {
        target == null -> "Set a target weight to estimate a date."
        trend.predictedTargetEpochMillis != null -> "At this pace, $target may land around ${formatFriendlyDate(trend.predictedTargetEpochMillis)}."
        else -> "Current trend is not moving toward $target yet."
    }
    return "$changeSentence Pace is about $pace per week. $targetSentence"
}

private fun formatFriendlyDate(epochMillis: Long): String {
    return Instant.ofEpochMilli(epochMillis).atZone(ZoneId.systemDefault()).format(shortDateFormatter)
}

private fun Double.trimNumber(): String {
    val rounded = ceil(this)
    return if (kotlin.math.abs(this - rounded) < 0.001) rounded.roundToInt().toString() else "%.1f".format(this)
}

private fun Context.writeText(uri: Uri, text: String) {
    contentResolver.openOutputStream(uri)?.bufferedWriter()?.use { it.write(text) }
        ?: throw UserStateError("Couldn't save to that file.")
}

private fun Context.readText(uri: Uri): String {
    return contentResolver.openInputStream(uri)?.bufferedReader()?.use { it.readText() }
        ?: throw UserStateError("Couldn't open that file.")
}

// Older screens share the mist palette until they get their own redesign pass.
private val Cream = Palette.Background
private val Ink = Palette.Ink
private val Slate = Palette.Muted
// Was #7D8A94 (3.0:1 on the page): the same muted as everywhere else, 4.9:1.
private val Muted = Palette.Muted
private val Brand = Palette.Button
private val BrandSoft = Palette.Muted
private val BrandTint = Palette.Pending
private val Wine = Palette.Ink
private val DialogSurface = Palette.Surface
private val FieldSurface = Palette.Surface
private val Border = Palette.Rule
private val SubtleBorder = Palette.Pending
private val BlueCard = Color(0xFF5B6E7B)
