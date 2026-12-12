package io.abbasi.daybook.mood.importer

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.ui.Mist
import io.abbasi.daybook.mood.ui.SETTINGS_MUTED
import io.abbasi.daybook.mood.ui.moodType
import io.abbasi.daybook.mood.ui.paperGrain
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.todayIn
import kotlin.time.Clock

/**
 * Settings → Mood's row (§3.13): "Bring in Daylio history", or after an import "Daylio history · brought in Sep 26 ·
 * Update from a newer export". [onPick] opens the platform's file picker, which hands its files to [model]. The sheet
 * for the dry run, confirm and result shows over Settings while [model] has one.
 */
@Composable
fun DaylioImportRow(model: DaylioImportViewModel, prefs: MoodPrefs, onPick: () -> Unit) {
    val zone = TimeZone.currentSystemDefault()
    val today = Clock.System.todayIn(zone)
    val detail = importRowDetail(prefs.daylioImportedAt, today, zone)
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = "Pick the export", role = Role.Button, onClick = onPick)
            .padding(vertical = 4.dp),
    ) {
        // Styled like the card's switch rows above it.
        Text(if (detail == null) "Bring in Daylio history" else "Daylio history", color = Mist.Ink, fontWeight = FontWeight.SemiBold)
        Text(detail ?: "Pick Daylio's CSV export, and its .daylio backup if you like.", color = SETTINGS_MUTED, style = MaterialTheme.typography.bodySmall)
    }
    model.screen?.let { DaylioImportSheet(it, model, today) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DaylioImportSheet(screen: ImportScreen, model: DaylioImportViewModel, today: LocalDate) {
    val type = moodType()
    val body = type.text(15.sp)
    val applying by rememberUpdatedState((screen as? ImportScreen.Ready)?.applying == true)
    ModalBottomSheet(
        onDismissRequest = model::dismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true, confirmValueChange = { !applying }),
        containerColor = Mist.Background,
        dragHandle = { BottomSheetDefaults.DragHandle(color = Mist.Rule) },
    ) {
        Column(
            Modifier
                .paperGrain()
                .verticalScroll(rememberScrollState())
                .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            val title = when (screen) {
                ImportScreen.Reading -> "Reading the export…"
                is ImportScreen.Refused -> "Nothing was brought in"
                is ImportScreen.Ready -> importQuestion(screen.plan, today)
                is ImportScreen.Done -> screen.title
            }
            Text(title, style = type.title.copy(fontSize = 30.sp, lineHeight = 36.sp), modifier = Modifier.padding(top = 8.dp))
            when (screen) {
                ImportScreen.Reading -> Unit
                is ImportScreen.Refused -> Text(screen.line, style = body)
                is ImportScreen.Done -> Text(screen.line, style = body)
                is ImportScreen.Ready -> {
                    importDetails(screen.plan, today).forEach { Text(it, style = body) }
                    // What stays in Daylio and what was skipped, quieter, so the counts lead.
                    importNotes(screen.plan).forEach { Text(it, style = type.text(14.sp, Mist.Muted)) }
                    removeLine(screen.plan)?.let { line ->
                        Row(
                            Modifier.fillMaxWidth().toggleable(screen.remove, enabled = !screen.applying, role = Role.Checkbox, onValueChange = model::setRemove),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = screen.remove,
                                onCheckedChange = null,
                                colors = CheckboxDefaults.colors(checkedColor = Mist.Button, uncheckedColor = Mist.Muted, checkmarkColor = Color.White),
                            )
                            Spacer(Modifier.width(12.dp))
                            Text(line, style = body, modifier = Modifier.weight(1f))
                        }
                    }
                    screen.error?.let { Alert(it) }
                }
            }
            Spacer(Modifier.height(4.dp))
            val ready = screen as? ImportScreen.Ready
            if (ready != null && !ready.plan.nothingNew) {
                Button(
                    onClick = model::bringIn,
                    enabled = !ready.applying,
                    modifier = Modifier.fillMaxWidth().height(54.dp),
                    shape = RoundedCornerShape(4.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Mist.Button, contentColor = Color.White),
                ) {
                    val label = when {
                        ready.applying && ready.plan.first -> "BRINGING IN…"
                        ready.applying -> "UPDATING…"
                        ready.plan.first -> "BRING IN"
                        else -> "UPDATE"
                    }
                    Text(label, style = type.text(15.sp, Color.White, FontWeight.SemiBold).copy(letterSpacing = 1.6.sp))
                }
            }
            if (screen != ImportScreen.Reading && ready?.applying != true) {
                TextButton(onClick = model::dismiss, modifier = Modifier.fillMaxWidth()) {
                    val label = when {
                        screen is ImportScreen.Done -> "Done"
                        ready != null && !ready.plan.nothingNew -> "Cancel"
                        else -> "Close"
                    }
                    Text(label, style = type.text(15.sp))
                }
            }
        }
    }
}

/** Ink text beside an orange bar: orange text on mist is too faint to read. */
@Composable
private fun Alert(text: String) {
    Text(
        text,
        style = moodType().text(15.sp),
        modifier = Modifier
            .fillMaxWidth()
            .drawBehind { drawRect(Mist.Accent, size = Size(3.dp.toPx(), size.height)) }
            .padding(start = 13.dp),
    )
}
