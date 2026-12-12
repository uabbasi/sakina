package io.abbasi.daybook.mood.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.Activity
import io.abbasi.daybook.mood.ActivityGroup
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.MoodState
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.mood.OTHER_GROUP
import io.abbasi.daybook.mood.Scale
import io.abbasi.daybook.mood.importer.UNNAMED
import io.abbasi.daybook.mood.activityIcon
import io.abbasi.daybook.mood.noteHasFormatting
import org.jetbrains.compose.resources.painterResource

// Step 2's scrolling list (MOOD_SPEC §3.2): find or add, the activity grid by group, scales, and the note.
// Every tap here changes a fill or a word, never a size; only collapsing a group you asked to collapse moves things.

/**
 * The form under step 2's header. [update] applies a change to the sheet's current draft, so a tap never works from
 * the copy that was current when its cell was built. The list is lazy: only the rows on screen are built, so a few
 * hundred activities open as fast as twelve.
 */
@Composable
internal fun EntryForm(
    draft: Draft,
    update: ((Draft) -> Draft) -> Unit,
    state: MoodState,
    /** The activities the entry had when the sheet opened: archived ones among them still show. */
    initialActivities: Set<String>,
    originalNoteHtml: String,
    viewModel: MoodViewModel,
    sheets: MoodSheets,
    modifier: Modifier = Modifier,
) {
    var query by remember { mutableStateOf("") }
    var addGroup by remember { mutableStateOf(sheets.lastAddGroup) }
    var addProblem by remember { mutableStateOf<String?>(null) }
    val q = query.trim()
    val canAdd = q.isNotEmpty() && state.activities.none { it.name.trim().equals(q, ignoreCase = true) }

    val shown = state.activities.filter { !it.archived || it.uid in initialActivities }
    val sorted = activitySort(state)
    val matching = if (q.isEmpty()) shown else shown.filter { it.name.contains(q, ignoreCase = true) }
    val toggle: (String) -> Unit = { uid ->
        update { d -> d.copy(activityUids = if (uid in d.activityUids) d.activityUids - uid else d.activityUids + uid) }
    }
    val add: (() -> Unit)? = if (!canAdd) null else {
        {
            viewModel.addActivity(
                q, addGroup,
                onAdded = { added ->
                    sheets.lastAddGroup = added.groupUid
                    addGroup = added.groupUid
                    query = ""
                    update { d -> d.copy(activityUids = d.activityUids + added.uid) }
                },
                onFailure = { addProblem = it },
            )
        }
    }
    val scales = state.scales.filter { !it.archived || it.uid in draft.scaleValues }
    val formatted = noteHasFormatting(originalNoteHtml)

    BoxWithConstraints(modifier.fillMaxWidth()) {
        // Five columns when a 60 dp cell fits (the Pixel at font scale 1.3 does), else four.
        val columns = if (maxWidth >= 300.dp) 5 else 4
        LazyColumn(Modifier.fillMaxSize().testTag("entry-form")) {
            item(key = "find") {
                Column {
                    FindField(query) {
                        query = it
                        addProblem = null
                    }
                    if (canAdd) AddGroupLine(state.groups.filterNot { it.archived }, addGroup, addProblem) { addGroup = it }
                }
            }
            activityGrid(state, matching, draft.activityUids, columns, sorted, viewModel, toggle, q, add)
            if (scales.isNotEmpty()) {
                item(key = "scales") {
                    Column {
                        SectionLabel("SCALES")
                        scales.forEach { scale ->
                            ScaleRow(scale, draft.scaleValues[scale.uid]) { value ->
                                update { d -> d.copy(scaleValues = if (value == null) d.scaleValues - scale.uid else d.scaleValues + (scale.uid to value)) }
                            }
                        }
                    }
                }
            }
            item(key = "note") {
                Column {
                    SectionLabel("NOTE")
                    NoteFields(draft, update, formatted)
                    Spacer(Modifier.height(16.dp))
                }
            }
        }
    }
}

/** How the grid orders activities: your order, A–Z or most used (the sort choice). */
@Composable
internal fun activitySort(state: MoodState): (List<Activity>) -> List<Activity> {
    val counts = remember(state.entries, state.prefs.activitySort) {
        if (state.prefs.activitySort == MoodPrefs.SORT_COUNT) state.entries.flatMap { it.activityUids }.groupingBy { it }.eachCount() else emptyMap()
    }
    return { list ->
        when (state.prefs.activitySort) {
            MoodPrefs.SORT_AZ -> list.sortedBy { it.name.lowercase() }
            MoodPrefs.SORT_COUNT -> list.sortedWith(compareByDescending<Activity> { counts[it.uid] ?: 0 }.thenBy { it.order }.thenBy { it.uid })
            else -> list.sortedWith(compareBy({ it.order }, { it.uid }))
        }
    }
}

/**
 * The activity grid under its group headers (one ACTIVITIES block with groups off), as lazy rows: the entry form's,
 * and + GOAL's first step. [add] puts the inline Add cell first; while there's a [query], every group shows open.
 */
internal fun LazyListScope.activityGrid(
    state: MoodState,
    activities: List<Activity>,
    picked: Set<String>,
    columns: Int,
    sorted: (List<Activity>) -> List<Activity>,
    viewModel: MoodViewModel,
    onToggle: (String) -> Unit,
    query: String = "",
    add: (() -> Unit)? = null,
) {
    if (!state.prefs.showGroups) {
        item(key = "all") { BlockHeader("ACTIVITIES", activities.count { it.uid in picked }, expanded = null, onToggle = null) }
        gridRows("all", columns, sortedFlat(activities, state.groups, sorted), picked, add, query, onToggle)
        return
    }
    val byGroup = activities.groupBy { it.groupUid }
    val known = state.groups.mapTo(HashSet()) { it.uid }
    val blocks = state.groups.filter { !it.archived || byGroup[it.uid].orEmpty().isNotEmpty() }.map { it to byGroup[it.uid].orEmpty() } +
        listOfNotNull(activities.filter { it.groupUid !in known }.takeIf { it.isNotEmpty() }?.let { ORPHANS to it })
    if (add != null) gridRows("add", columns, emptyList(), picked, add, query, onToggle)
    blocks.forEach { (group, inGroup) ->
        if (query.isNotEmpty() && inGroup.isEmpty()) return@forEach
        val expanded = group.expanded || query.isNotEmpty()
        item(key = "group-${group.uid}") {
            BlockHeader(
                group.name.uppercase(), inGroup.count { it.uid in picked }, expanded,
                onToggle = if (query.isNotEmpty() || group === ORPHANS) null else { { viewModel.setGroupExpanded(group.uid, !group.expanded) } },
                modifier = Modifier.testTag("group-${group.uid}"),
            )
        }
        if (expanded) gridRows("g-${group.uid}", columns, sorted(inGroup), picked, null, query, onToggle)
    }
}

/** Activities whose group is gone (Bring back can bring such a row): shown at the end, under OTHER. */
private val ORPHANS = ActivityGroup(uid = "", name = OTHER_GROUP)

/** With groups off: one grid, in group order, then each group's own order. */
private fun sortedFlat(list: List<Activity>, groups: List<ActivityGroup>, sorted: (List<Activity>) -> List<Activity>): List<Activity> {
    val groupOrder = groups.withIndex().associate { (i, g) -> g.uid to i }
    return sorted(list).sortedBy { groupOrder[it.groupUid] ?: Int.MAX_VALUE }
}

@Composable
private fun FindField(query: String, onChange: (String) -> Unit) {
    val type = moodType()
    val style = type.text(15.sp, Mist.Ink)
    BasicTextField(
        value = query,
        onValueChange = onChange,
        singleLine = true,
        textStyle = style,
        cursorBrush = SolidColor(Mist.Button),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None),
        modifier = Modifier.fillMaxWidth().padding(top = 10.dp).testTag("find-field"),
        decorationBox = { field ->
            Column {
                Box(Modifier.padding(vertical = 10.dp)) {
                    if (query.isEmpty()) BasicText("Find or add an activity", style = style.copy(color = Mist.Muted), maxLines = 1)
                    field()
                }
                Box(Modifier.fillMaxWidth().height(1.dp).background(Mist.Rule))
            }
        },
    )
}

/** "in Hobbies ▾" under the find field, while typing a name that isn't there yet: the group the inline Add uses. */
@Composable
private fun AddGroupLine(groups: List<ActivityGroup>, groupUid: String?, problem: String?, onPick: (String?) -> Unit) {
    val type = moodType()
    var menu by remember { mutableStateOf(false) }
    val name = groups.firstOrNull { it.uid == groupUid }?.name ?: OTHER_GROUP
    Box {
        Row(
            Modifier
                .clickable(onClickLabel = "Choose group") { menu = true }
                .padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            FitText(problem ?: "in $name", type.text(13.sp, if (problem != null) Mist.Ink else Mist.Muted))
            if (problem == null) {
                Spacer(Modifier.width(4.dp))
                Chevron(10.dp, Mist.Muted)
            }
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }, containerColor = Mist.Surface) {
            val choices = groups.map { it.uid to it.name } + if (groups.none { it.name == OTHER_GROUP }) listOf(null to OTHER_GROUP) else emptyList()
            choices.forEach { (uid, label) ->
                DropdownMenuItem(text = { Text(label, style = type.text(16.sp)) }, onClick = {
                    menu = false
                    onPick(uid)
                })
            }
        }
    }
}

/** A group's header (or ACTIVITIES with groups off): its name, how many are picked, and a chevron to fold it. */
@Composable
private fun BlockHeader(title: String, picked: Int, expanded: Boolean?, onToggle: (() -> Unit)?, modifier: Modifier = Modifier) {
    val type = moodType()
    Row(
        modifier
            .fillMaxWidth()
            .then(if (onToggle != null) Modifier.clickable(onClickLabel = if (expanded == true) "Collapse" else "Expand", onClick = onToggle) else Modifier)
            .semantics { if (expanded != null) stateDescription = if (expanded) "Expanded" else "Collapsed" }
            .padding(top = 18.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        FitText(title, type.label, Modifier.weight(1f))
        FitText(if (picked > 0) "$picked" else "", type.label.copy(color = Mist.Ink, textAlign = TextAlign.End), Modifier.width(28.dp))
        Spacer(Modifier.width(6.dp))
        if (expanded != null) Chevron(12.dp, Mist.Muted, pointsRight = !expanded) else Spacer(Modifier.width(12.dp))
    }
}

/** Rows of [columns] cells, one lazy item each; with [add], the first cell is Add "name". */
private fun LazyListScope.gridRows(
    key: String,
    columns: Int,
    activities: List<Activity>,
    picked: Set<String>,
    add: (() -> Unit)?,
    query: String,
    onToggle: (String) -> Unit,
) {
    // null stands for the Add cell.
    val rows = ((if (add != null) listOf<Activity?>(null) else emptyList()) + activities).chunked(columns)
    items(rows.size, key = { "$key-$it" }) { i ->
        Row(Modifier.fillMaxWidth().padding(bottom = 4.dp)) {
            rows[i].forEach { activity ->
                if (activity == null) {
                    AddCell(query, Modifier.weight(1f), checkNotNull(add))
                } else {
                    ActivityCell(activity, activity.uid in picked, Modifier.weight(1f)) { onToggle(activity.uid) }
                }
            }
            repeat(columns - rows[i].size) { Spacer(Modifier.weight(1f)) }
        }
    }
}

/**
 * Labels are always two lines tall, so rows line up and a heavier selected label never changes a height. Font scaling
 * is nonlinear on Android 14 and up, so it's one line's height doubled, not the height of 30 sp.
 */
@Composable
private fun labelHeight() = with(LocalDensity.current) { LABEL_LINE.toDp() * 2 + 2.dp }

private val LABEL_LINE = 13.sp

@Composable
private fun ActivityCell(activity: Activity, selected: Boolean, modifier: Modifier, onToggle: () -> Unit) {
    val type = moodType()
    val icon = activityIcon(activity.icon)
    Column(
        modifier
            .toggleable(value = selected, interactionSource = null, indication = null, role = Role.Checkbox) { onToggle() }
            .testTag("cell-${activity.uid}"),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            Modifier
                .size(44.dp)
                .clip(CircleShape)
                .background(if (selected) Mist.Button else Color.Transparent)
                .then(if (selected) Modifier else Modifier.border(1.dp, Mist.Rule, CircleShape)),
            contentAlignment = Alignment.Center,
        ) {
            val tint = if (selected) Color.White else Mist.Muted
            if (icon != null) {
                Image(painterResource(icon), contentDescription = null, colorFilter = ColorFilter.tint(tint), modifier = Modifier.size(20.dp))
            } else {
                BasicText(activity.name.trim().take(1).uppercase(), style = type.text(17.sp, tint, FontWeight.Medium), modifier = Modifier.clearAndSetSemantics {})
            }
        }
        Spacer(Modifier.height(4.dp))
        val label = buildAnnotatedString {
            append(activity.name)
            if (activity.archived) withStyle(SpanStyle(fontSize = 10.sp, color = Mist.Muted, fontWeight = FontWeight.Normal)) { append("\narchived") }
        }
        FitText(
            label,
            cellLabel(type, selected),
            Modifier.fillMaxWidth().height(labelHeight()).padding(horizontal = 2.dp),
            maxLines = 2,
            minLines = 2,
            wholeWords = true,
        )
    }
}

private fun cellLabel(type: MoodType, selected: Boolean): TextStyle =
    type.text(12.sp, if (selected) Mist.Ink else Mist.Muted, if (selected) FontWeight.Medium else FontWeight.Normal)
        .copy(textAlign = TextAlign.Center, lineHeight = LABEL_LINE)

/** The inline Add: 'Add "kite flying"' with an orange +, making the activity and picking it. */
@Composable
private fun AddCell(name: String, modifier: Modifier, onClick: () -> Unit) {
    val type = moodType()
    Column(modifier.clickable(onClickLabel = "Add $name", onClick = onClick).testTag("add-cell"), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.size(44.dp).clip(CircleShape).border(1.dp, Mist.Rule, CircleShape), contentAlignment = Alignment.Center) {
            BasicText("+", style = type.text(22.sp, Mist.Accent, FontWeight.Medium), modifier = Modifier.clearAndSetSemantics {})
        }
        Spacer(Modifier.height(4.dp))
        FitText(
            "Add \"$name\"",
            cellLabel(type, selected = true),
            Modifier.fillMaxWidth().height(labelHeight()).padding(horizontal = 2.dp),
            maxLines = 2,
            minLines = 2,
            wholeWords = true,
        )
    }
}

@Composable
private fun SectionLabel(text: String) {
    val type = moodType()
    FitText(text, type.label, Modifier.fillMaxWidth().padding(top = 22.dp, bottom = 8.dp))
}

// ---- scales ----

/** "OK · 3 of 5", "5 of 10 points", "1h 30m", or "—". */
internal fun scaleValueText(scale: Scale, value: Int?): String = when {
    value == null -> "—"
    scale.type == Scale.TEXT -> scale.steps.getOrNull(value - 1)?.takeIf { it != UNNAMED }?.let { "$it · " }.orEmpty() + "$value of ${scale.steps.size}"
    scale.type == Scale.TIME -> minutesText(value)
    else -> "$value of ${scale.range.last}" + scale.unit?.takeIf { it.isNotEmpty() }?.let { " $it" }.orEmpty()
}

/** "45m", "1h 30m", "2h". */
internal fun minutesText(minutes: Int): String = when {
    minutes < 60 -> "${minutes}m"
    minutes % 60 == 0 -> "${minutes / 60}h"
    else -> "${minutes / 60}h ${minutes % 60}m"
}

/** One fixed-height row per scale: the name and value, then boxes, or a − value + stepper. */
@Composable
private fun ScaleRow(scale: Scale, value: Int?, onChange: (Int?) -> Unit) {
    val type = moodType()
    Column(Modifier.fillMaxWidth().padding(bottom = 14.dp).testTag("scale-${scale.uid}")) {
        val range = scale.range
        val boxes = scale.type == Scale.TEXT || (scale.type == Scale.NUMBER && range.count() <= 10)
        Row(Modifier.fillMaxWidth()) {
            FitText(scale.name, type.text(15.sp), Modifier.weight(1f))
            // A stepper shows its value once, between its buttons.
            FitText(if (boxes) scaleValueText(scale, value) else "", type.text(15.sp).copy(textAlign = TextAlign.End), Modifier.weight(1f))
        }
        Spacer(Modifier.height(8.dp))
        Box(Modifier.fillMaxWidth().height(40.dp), contentAlignment = Alignment.Center) {
            if (boxes) {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                    range.forEachIndexed { index, n ->
                        val filled = value != null && n <= value
                        val spoken = buildString {
                            append(scale.name).append(", ")
                            scale.steps.getOrNull(index)?.takeIf { scale.type == Scale.TEXT && it != UNNAMED }?.let { append(it).append(", ") }
                            append("${index + 1} of ${range.count()}")
                        }
                        Box(
                            Modifier
                                .weight(1f)
                                .height(34.dp)
                                .clip(RoundedCornerShape(2.dp))
                                .background(if (filled) Mist.Button else Mist.Pending)
                                .selectable(selected = value == n, interactionSource = null, indication = null, role = Role.RadioButton) {
                                    onChange(if (value == n) null else n)
                                }
                                .semantics(mergeDescendants = true) { contentDescription = spoken },
                            contentAlignment = Alignment.Center,
                        ) {
                            BasicText("$n", style = type.text(13.sp, if (filled) Color.White else Mist.Muted), modifier = Modifier.clearAndSetSemantics {})
                        }
                    }
                }
            } else {
                // Number scales over 10 values, and time scales in 15-minute steps.
                val step = if (scale.type == Scale.TIME) 15 else 1
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                    StepButton("−", "Less ${scale.name}") { onChange(((value ?: range.first + step) - step).coerceIn(range)) }
                    FitText(
                        scaleValueText(scale, value),
                        type.text(17.sp).copy(textAlign = TextAlign.Center),
                        Modifier.weight(1f).clickable(enabled = value != null, onClickLabel = "Clear") { onChange(null) },
                    )
                    StepButton("+", "More ${scale.name}") { onChange(((value ?: range.first - step) + step).coerceIn(range)) }
                }
            }
        }
    }
}

@Composable
private fun StepButton(label: String, spoken: String, onClick: () -> Unit) {
    val type = moodType()
    Box(
        Modifier
            .size(40.dp)
            .clip(CircleShape)
            .background(Mist.Surface)
            .clickable(onClickLabel = spoken, onClick = onClick)
            .semantics { contentDescription = spoken },
        contentAlignment = Alignment.Center,
    ) {
        BasicText(label, style = type.text(20.sp), modifier = Modifier.clearAndSetSemantics {})
    }
}

// ---- note ----

/**
 * The note: a one-line title slot showing "+ TITLE" until tapped, when that same line becomes the title field
 * (nothing below moves), the formatted-note line for a Daylio note with bold or lists, and the note field, which
 * grows to about 8 lines and then scrolls inside itself. Neither field takes focus by itself.
 */
@Composable
private fun NoteFields(draft: Draft, update: ((Draft) -> Draft) -> Unit, formatted: Boolean) {
    val type = moodType()
    var titleOpen by remember { mutableStateOf(draft.noteTitle.isNotEmpty()) }
    var focusTitle by remember { mutableStateOf(false) }
    val titleFocus = remember { FocusRequester() }
    Box(Modifier.fillMaxWidth().height(48.dp).testTag("title-slot"), contentAlignment = Alignment.CenterStart) {
        if (titleOpen) {
            val style = type.text(17.sp, Mist.Ink, FontWeight.Medium)
            BasicTextField(
                value = draft.noteTitle,
                onValueChange = { text -> update { it.copy(noteTitle = text.take(200)) } },
                singleLine = true,
                textStyle = style,
                cursorBrush = SolidColor(Mist.Button),
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                modifier = Modifier.fillMaxWidth().focusRequester(titleFocus),
                decorationBox = { field ->
                    Box {
                        if (draft.noteTitle.isEmpty()) BasicText("Title", style = style.copy(color = Mist.Muted, fontWeight = FontWeight.Normal))
                        field()
                    }
                },
            )
            LaunchedEffect(focusTitle) { if (focusTitle) titleFocus.requestFocus() }
        } else {
            QuietAction("Title", onClick = {
                titleOpen = true
                focusTitle = true
            }, modifier = Modifier.offset(x = (-8).dp)) // its + lines up with the text above
        }
    }
    if (formatted) {
        FitText("Editing keeps your words; bold and lists become plain text.", type.text(13.sp, Mist.Muted), Modifier.padding(bottom = 6.dp), maxLines = 2, minLines = 2)
    }
    val style = type.text(16.sp, Mist.Ink).copy(lineHeight = 22.sp)
    BasicTextField(
        value = draft.noteText,
        onValueChange = { text -> update { it.copy(noteText = text) } },
        textStyle = style,
        minLines = 3,
        maxLines = 8,
        cursorBrush = SolidColor(Mist.Button),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(4.dp))
            .background(Mist.Surface)
            .border(1.dp, Mist.Rule, RoundedCornerShape(4.dp))
            .padding(12.dp)
            .testTag("note-field"),
        decorationBox = { field ->
            Box {
                if (draft.noteText.isEmpty()) BasicText("A few words, if you like", style = style.copy(color = Mist.Muted))
                field()
            }
        },
    )
}
