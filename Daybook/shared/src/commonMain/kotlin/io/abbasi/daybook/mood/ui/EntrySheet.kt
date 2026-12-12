package io.abbasi.daybook.mood.ui

import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillBody
import io.abbasi.daybook.ui.StillButtonKind
import io.abbasi.daybook.ui.StillDialog
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SharedTransitionLayout
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.FUTURE_LINE
import io.abbasi.daybook.mood.Mood
import io.abbasi.daybook.mood.MoodEntry
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.clockText
import io.abbasi.daybook.mood.defaultMoodUid
import io.abbasi.daybook.mood.editedNoteHtml
import io.abbasi.daybook.mood.isFuture
import io.abbasi.daybook.mood.noteText
import io.abbasi.daybook.mood.sheetTitle
import kotlinx.coroutines.launch
import kotlinx.datetime.LocalDate

/** What the sheet is editing; it becomes a [MoodEntry] on SAVE. The note is edited as plain text. */
internal data class Draft(
    /** Blank for a new entry. */
    val uid: String,
    val date: LocalDate,
    val minuteOfDay: Int,
    val moodUid: String?,
    val activityUids: Set<String> = emptySet(),
    val scaleValues: Map<String, Int> = emptyMap(),
    val noteTitle: String = "",
    val noteText: String = "",
    val favorite: Boolean = false,
) {
    fun toEntry(original: MoodEntry?): MoodEntry {
        val base = original ?: MoodEntry(uid = "", date = "", minuteOfDay = 0, moodUid = "")
        return base.copy(
            date = date.toString(),
            minuteOfDay = minuteOfDay,
            moodUid = checkNotNull(moodUid),
            activityUids = activityUids,
            scaleValues = scaleValues,
            // An untouched title or note keeps its exact bytes (§4.1).
            noteTitle = if (noteTitle == original?.noteTitle) noteTitle else noteTitle.trim(),
            noteHtml = editedNoteHtml(original?.noteHtml.orEmpty(), noteText),
            favorite = favorite,
        )
    }
}

/** The five faces step 1 shows, rad first: each level's default mood. */
internal fun faceMoods(state: MoodState): List<Mood> =
    (5 downTo 1).map { level -> state.moods.firstOrNull { it.level == level && it.isDefault } ?: Mood(defaultMoodUid(level), level, "") }

/** "good, mood 4 of 5" for TalkBack (§3.14). */
internal fun faceLabel(mood: Mood) = "${mood.name}, mood ${mood.level} of 5"

private fun startDraft(sheet: MoodSheet, original: MoodEntry?, state: MoodState): Draft = when {
    original != null -> Draft(
        uid = original.uid,
        date = LocalDate.parse(original.date),
        minuteOfDay = original.minuteOfDay,
        moodUid = original.moodUid,
        activityUids = original.activityUids,
        scaleValues = original.scaleValues,
        noteTitle = original.noteTitle,
        noteText = noteText(original.noteHtml),
        favorite = original.favorite,
    )
    sheet is MoodSheet.New -> Draft(
        uid = "", date = sheet.date, minuteOfDay = sheet.minuteOfDay,
        moodUid = sheet.level?.let { level -> faceMoods(state).first { it.level == level }.uid },
    )
    else -> error("no draft for $sheet")
}

private enum class Ask { Discard, Delete }

/**
 * The entry sheet (§3.2): one full-height sheet over the current tab, step 1 the faces, step 2 the form with SAVE
 * pinned. SAVE closes it at once; a failed write brings it back with everything in it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun EntrySheet(open: MoodSheets.Open, state: MoodState, viewModel: MoodViewModel, sheets: MoodSheets, pickDateTime: DateTimePicker) {
    val editUid = (open.sheet as? MoodSheet.Edit)?.uid
    val original = remember(editUid) { editUid?.let { uid -> state.entries.firstOrNull { it.uid == uid } } }
    if (editUid != null && original == null) {
        // Deleted elsewhere since the tap: nothing to edit.
        LaunchedEffect(open.key) { sheets.close(open.key) }
        return
    }
    val start = remember { startDraft(open.sheet, original, state) }
    var draft by remember { mutableStateOf(open.draft ?: start) }
    var step by remember { mutableIntStateOf(if (draft.moodUid == null) 1 else 2) }
    var asking by remember { mutableStateOf<Ask?>(null) }
    var picking by remember { mutableStateOf(false) }
    // Only a face tapped on a new entry is nothing to lose.
    val dirty = if (original == null) draft.copy(moodUid = start.moodUid) != start else draft != start
    val dirtyNow by rememberUpdatedState(dirty)
    val closing = remember { booleanArrayOf(false) }
    val feedback = moodFeedback()
    val scope = rememberCoroutineScope()
    val sheetState = rememberModalBottomSheetState(
        skipPartiallyExpanded = true,
        confirmValueChange = { value ->
            if (value == SheetValue.Hidden && dirtyNow && !closing[0]) {
                asking = Ask.Discard
                false
            } else {
                true
            }
        },
    )
    fun close() {
        closing[0] = true
        scope.launch { sheetState.hide() }.invokeOnCompletion { sheets.close(open.key) }
    }
    fun save() {
        val saving = draft
        val entry = saving.toEntry(original)
        val word = state.moodByUid[entry.moodUid]?.name.orEmpty()
        close()
        viewModel.save(
            entry,
            onSaved = {
                feedback.saved()
                feedback.announce("Saved, $word")
            },
            onFailure = { line -> sheets.reopen(open.sheet, saving, line) },
        )
    }

    // A phone with no activities gets the starter set the first time the sheet opens (§4.1).
    LaunchedEffect(Unit) { viewModel.sheetOpening() }
    val type = moodType()
    val future = isFuture(draft.date, draft.minuteOfDay, state.now)
    val palette = state.prefs.palette
    ModalBottomSheet(
        onDismissRequest = { sheets.close(open.key) },
        sheetState = sheetState,
        containerColor = Mist.Background,
        dragHandle = { BottomSheetDefaults.DragHandle(color = Mist.Rule) },
    ) {
        // Back asks first too: the sheet's own back handling doesn't consult confirmValueChange.
        SheetBackHandler(enabled = dirty && asking == null) { asking = Ask.Discard }
        SharedTransitionLayout(
            Modifier
                .fillMaxHeight()
                .paperGrain()
                .imePadding(),
        ) {
            AnimatedContent(
                targetState = step,
                transitionSpec = { fadeIn(tween(300)) togetherWith fadeOut(tween(300)) },
                label = "entry step",
            ) { shown ->
                val faceShared: @Composable (Int) -> Modifier = { level ->
                    Modifier.sharedElement(rememberSharedContentState("face-$level"), this@AnimatedContent, boundsTransform = { _, _ -> tween(300) })
                }
                Column(Modifier.fillMaxSize().padding(horizontal = 22.dp)) {
                    if (shown == 1) {
                        FitText(sheetTitle(draft.date, state.today), type.title, Modifier.padding(top = 8.dp, bottom = 4.dp).testTag("sheet-title"))
                        DateLine(draft, state) { picking = true }
                        FutureSlot(future)
                        Spacer(Modifier.height(28.dp))
                        // Five equal columns: at font scale 1.3 five 68 dp faces don't fit the row.
                        Row(Modifier.fillMaxWidth()) {
                            faceMoods(state).forEach { mood ->
                                FaceButton(mood, palette, 56.dp, 13.sp, enabled = !future, Modifier.weight(1f), faceModifier = faceShared(mood.level)) {
                                    feedback.faceClick()
                                    draft = draft.copy(moodUid = mood.uid)
                                    step = 2
                                }
                            }
                        }
                    } else {
                        val mood = state.moodByUid[draft.moodUid] ?: faceMoods(state)[1]
                        Header(
                            mood, palette, draft.favorite, isNew = original == null, faceModifier = faceShared(mood.level),
                            onFace = { step = 1 },
                            onFavorite = { draft = draft.copy(favorite = !draft.favorite) },
                            onDelete = { asking = Ask.Delete },
                        )
                        DateLine(draft, state) { picking = true }
                        FutureSlot(future)
                        EntryForm(
                            draft, { change -> draft = change(draft) }, state, start.activityUids, original?.noteHtml.orEmpty(), viewModel, sheets,
                            Modifier.weight(1f),
                        )
                        open.error?.let { FitText(it, type.text(14.sp, Mist.Ink), Modifier.padding(vertical = 8.dp), maxLines = 2) }
                        SaveButton(enabled = !future, onClick = ::save)
                        Spacer(Modifier.height(16.dp))
                    }
                }
            }
        }
    }

    if (picking) {
        pickDateTime(if (original == null) "Entry time" else "Move entry", draft.date, draft.minuteOfDay, { date, minute ->
            draft = draft.copy(date = date, minuteOfDay = minute)
            picking = false
        }) { picking = false }
    }
    when (asking) {
        Ask.Discard -> MoodDialog(
            title = "Discard this entry?",
            text = "What you picked won't be kept.",
            confirm = "Discard",
            dismiss = "Keep editing",
            onConfirm = {
                asking = null
                close()
            },
            onDismiss = { asking = null },
        )
        Ask.Delete -> if (original != null) {
            val name = state.moodByUid[original.moodUid]?.name.orEmpty()
            MoodDialog(
                title = "Delete this entry?",
                text = "$name, ${dayText(LocalDate.parse(original.date), state.today)} at ${clockText(original.minuteOfDay)}. This cannot be undone.",
                confirm = "Delete",
                dismiss = "Cancel",
                confirmColor = DELETE_RED,
                onConfirm = {
                    asking = null
                    viewModel.delete(original.uid)
                    close()
                },
                onDismiss = { asking = null },
            )
        }
        null -> Unit
    }
}

private val DELETE_RED = Color(0xFFB3261E)

/** A face with its name under it, as a button: step 1 (56 dp) and the MOOD tab (44 dp). Rows give each an equal [modifier] weight. */
@Composable
internal fun FaceButton(
    mood: Mood,
    palette: String,
    size: Dp,
    nameSize: TextUnit,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    faceModifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val type = moodType()
    Column(
        modifier = modifier
            .alpha(if (enabled) 1f else 0.35f)
            .clip(RoundedCornerShape(6.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .semantics(mergeDescendants = true) {
                contentDescription = faceLabel(mood)
                role = Role.Button
            }
            .testTag("face-${mood.level}"),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        MoodFace(mood.level, palette, size, faceModifier)
        Spacer(Modifier.height(6.dp))
        FitText(mood.name, type.text(nameSize, Mist.Ink).copy(textAlign = TextAlign.Center), Modifier.fillMaxWidth().clearAndSetSemantics {})
    }
}

/** "Today · 9:41 PM" with a small chevron; it opens the date and time wheels. */
@Composable
private fun DateLine(draft: Draft, state: MoodState, onClick: () -> Unit) {
    val type = moodType()
    Row(
        Modifier
            .clickable(onClickLabel = "Change date and time", onClick = onClick)
            .padding(vertical = 6.dp)
            .testTag("date-line"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FitText("${dayName(draft.date, state.today)} · ${clockText(draft.minuteOfDay)}", type.text(15.sp, Mist.Muted))
        Spacer(Modifier.width(4.dp))
        Chevron(12.dp, Mist.Muted)
    }
}

/** "That day hasn't come yet.", in a slot that's always there. */
@Composable
private fun FutureSlot(future: Boolean) {
    val type = moodType()
    FitText(
        if (future) FUTURE_LINE else "",
        type.text(13.sp, Mist.Ink),
        Modifier.fillMaxWidth().testTag("future-line"),
    )
}

/** Step 2's header: the chosen face (tap to change), its name, the star, and ⋯ (Favorite, Delete). */
@Composable
private fun Header(
    mood: Mood,
    palette: String,
    favorite: Boolean,
    isNew: Boolean,
    faceModifier: Modifier,
    onFace: () -> Unit,
    onFavorite: () -> Unit,
    onDelete: () -> Unit,
) {
    val type = moodType()
    var menu by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(top = 8.dp).testTag("sheet-header"), verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier
                .clip(RoundedCornerShape(50))
                .clickable(onClickLabel = "Change mood", onClick = onFace)
                .semantics { contentDescription = faceLabel(mood) }
                .padding(4.dp),
        ) {
            MoodFace(mood.level, palette, 32.dp, faceModifier)
        }
        Spacer(Modifier.width(10.dp))
        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
            FitText(mood.name, type.text(26.sp, Mist.Ink, FontWeight.Medium), Modifier.weight(1f, fill = false))
            Spacer(Modifier.width(8.dp))
            // Always laid out, so starring moves nothing.
            Star(16.dp, Mist.Ink, filled = true, Modifier.alpha(if (favorite) 1f else 0f).clearAndSetSemantics {})
        }
        Box {
            Box(
                Modifier
                    .size(44.dp)
                    .clip(RoundedCornerShape(50))
                    .clickable(onClickLabel = "More") { menu = true }
                    .semantics { contentDescription = "More" },
                contentAlignment = Alignment.Center,
            ) {
                MoreDots(20.dp, Mist.Muted)
            }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = Mist.Surface) {
                DropdownMenuItem(
                    text = { Text(if (favorite) "Unfavorite" else "Favorite", style = type.text(16.sp)) },
                    onClick = {
                        menu = false
                        onFavorite()
                    },
                )
                if (!isNew) {
                    DropdownMenuItem(
                        text = { Text("Delete", style = type.text(16.sp)) },
                        onClick = {
                            menu = false
                            onDelete()
                        },
                    )
                }
            }
        }
    }
}

/** The pinned 54 dp slate SAVE, styled like START FAST. */
@Composable
private fun SaveButton(enabled: Boolean, onClick: () -> Unit) {
    val type = moodType()
    Box(
        Modifier
            .fillMaxWidth()
            .height(54.dp)
            .clip(RoundedCornerShape(4.dp))
            .background(if (enabled) Mist.Button else Mist.Completed)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .testTag("save"),
        contentAlignment = Alignment.Center,
    ) {
        FitText("SAVE", type.text(15.sp, Color.White, FontWeight.SemiBold).copy(letterSpacing = 1.6.sp))
    }
}

@Composable
internal fun MoodDialog(
    title: String,
    text: String,
    confirm: String,
    dismiss: String,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
    confirmColor: Color = Mist.Button,
) {
    StillDialog(
        title = title,
        onDismiss = onDismiss,
        confirm = StillAction(confirm, onConfirm, if (confirmColor == Mist.Button) StillButtonKind.Primary else StillButtonKind.Danger),
        dismiss = StillAction(dismiss, onDismiss, StillButtonKind.Quiet),
    ) {
        StillBody(text)
    }
}
