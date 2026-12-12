package org.myfastingapp.app.ui

import io.abbasi.daybook.ui.StillButton
import io.abbasi.daybook.ui.StillButtonKind
import org.myfastingapp.app.domain.userMessage
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import org.myfastingapp.app.backup.BackupOffer
import org.myfastingapp.app.backup.CopyPick
import org.myfastingapp.app.backup.InstallBackups
import org.myfastingapp.app.backup.backupStatusLines
import org.myfastingapp.app.backup.copyLine
import org.myfastingapp.app.backup.installRowLines

private val bodyStyle = TextStyle(fontFamily = Hanken, fontSize = 14.sp, lineHeight = 19.sp, color = Palette.Ink)
private val noteStyle = TextStyle(fontFamily = Hanken, fontSize = 12.sp, lineHeight = 16.sp, color = Palette.Muted)

/**
 * Ink text with an orange bar beside it: orange text on mist is too faint to read (3.1:1). [small] goes under it
 * in smaller grey text. It shrinks, down to 60%, to stay within [fitLines] lines and the height it's given.
 */
@Composable
internal fun BackupAlert(text: String, modifier: Modifier = Modifier, fitLines: Int, small: String? = null) {
    val shown = buildAnnotatedString {
        append(text)
        small?.let { withStyle(SpanStyle(fontSize = 0.86.em, color = Palette.Muted)) { append("\n$it") } }
    }
    // The bar is drawn, not laid out beside the text, so the text gets all the height it's given; the line
    // height is in em so it shrinks with the text.
    BasicText(
        shown,
        style = bodyStyle.copy(lineHeight = (19f / 14f).em),
        maxLines = fitLines,
        autoSize = TextAutoSize.StepBased(minFontSize = bodyStyle.fontSize * 0.6f, maxFontSize = bodyStyle.fontSize, stepSize = 0.5.sp),
        modifier = modifier
            .drawBehind { drawRect(Palette.Accent, size = Size(3.dp.toPx(), size.height)) }
            .padding(start = 13.dp, top = 2.dp, bottom = 2.dp),
    )
}

/** Settings → Home server: where the backups stand, Back up now and Restore. */
@Composable
internal fun HomeServerBackup(viewModel: MyFastingAppViewModel) {
    if (!viewModel.homeBackupConfigured) {
        Text("This build has no home backup server. You can export your Daybook data to a file.", style = noteStyle)
        return
    }
    val state by viewModel.backupState.collectAsStateWithLifecycle()
    val installId by viewModel.installId.collectAsStateWithLifecycle()
    val busy by viewModel.backingUp.collectAsStateWithLifecycle()
    val lines = backupStatusLines(state, installId, System.currentTimeMillis())
    // A problem takes the status line's place in a slot three lines high at any font scale, so a problem
    // showing or clearing moves nothing below it.
    val alert = lines.alert ?: lines.line.takeIf { lines.small != null }
    val threeLines = rememberTextMeasurer().measure("\n\n", bodyStyle).size.height
    val slot = with(LocalDensity.current) { threeLines.toDp() } + 4.dp // and the alert's padding
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(
            Modifier
                .fillMaxWidth()
                .height(slot),
        ) {
            if (alert == null) {
                BasicText(
                    lines.line,
                    style = bodyStyle,
                    maxLines = 3,
                    autoSize = TextAutoSize.StepBased(minFontSize = bodyStyle.fontSize * 0.6f, maxFontSize = bodyStyle.fontSize, stepSize = 0.5.sp),
                )
            } else {
                BackupAlert(alert, fitLines = Int.MAX_VALUE, small = lines.small) // the slot's height is the limit
            }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            StillButton(if (busy) "Backing up…" else "Back up now", viewModel::backUpNow, Modifier.weight(1f), enabled = !busy)
            StillButton("Restore", viewModel::openRestore, Modifier.weight(1f), StillButtonKind.Secondary)
        }
        Text("Your home server stores your backups. Its administrator can read them.", style = noteStyle)
    }
}

/**
 * The Bring back sheet at launch ([BackupOffer.fullList] false: a preselected row and Not now), or Settings →
 * Restore (every install, this one marked "This phone"). Tapping a row shows its copies, newest first.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun RestoreSheet(offer: BackupOffer, viewModel: MyFastingAppViewModel, showMessage: (String) -> Unit) {
    val bringingBack by viewModel.bringingBack.collectAsStateWithLifecycle()
    // It can't be swiped away while a Bring back runs, so its result has somewhere to show.
    val busy by rememberUpdatedState(bringingBack)
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true, confirmValueChange = { !busy })
    val scope = rememberCoroutineScope()
    val now = remember(offer) { System.currentTimeMillis() }
    var picked by remember(offer) { mutableStateOf(offer.preselected) }
    var open by remember(offer) { mutableStateOf(offer.preselected?.install) }
    var preview by remember(offer) { mutableStateOf<BringBackPreview?>(null) }
    var checking by remember(offer) { mutableStateOf(false) }
    val result by viewModel.bringBackResult.collectAsStateWithLifecycle()

    ModalBottomSheet(onDismissRequest = viewModel::closeRestore, sheetState = sheetState, containerColor = Palette.Background) {
        // After a Bring back its result stays here, in place of the list, until it's closed.
        result?.let { done ->
            BringBackDone(done, onClose = viewModel::closeRestore)
            return@ModalBottomSheet
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(start = 22.dp, end = 22.dp, bottom = 24.dp),
        ) {
            // Like ScreenTitle, a little smaller and with a line height, since this one wraps.
            Text(
                if (offer.fullList) "Restore" else "Restore your history?",
                fontFamily = Hanken,
                fontWeight = FontWeight.Light,
                fontSize = 32.sp,
                lineHeight = 38.sp,
                color = Palette.Ink,
                modifier = Modifier.padding(top = 18.dp, bottom = 8.dp),
            )
            Text(if (offer.fullList) "Backups for ${offer.login}" else "(${offer.login})", style = bodyStyle.copy(color = Palette.Muted))
            Spacer(Modifier.height(14.dp))
            Rule()
            offer.rows.forEach { row ->
                InstallRow(
                    row = row,
                    now = now,
                    thisPhone = offer.fullList && row.id == offer.installId,
                    selected = picked?.install == row.id,
                    onClick = {
                        open = if (open == row.id) null else row.id
                        (row.newestWithData ?: row.backups.firstOrNull())?.let { picked = CopyPick(row.id, it.name) }
                    },
                )
                // Older copies, when there are any.
                if (open == row.id && row.backups.size > 1) {
                    row.backups.forEach { copy ->
                        CopyRow(copyLine(copy, now), selected = picked == CopyPick(row.id, copy.name)) { picked = CopyPick(row.id, copy.name) }
                    }
                    Spacer(Modifier.height(6.dp))
                }
                Rule()
            }
            Spacer(Modifier.height(20.dp))
            Button(
                onClick = {
                    val pick = picked ?: return@Button
                    checking = true
                    scope.launch {
                        viewModel.previewBringBack(pick)
                            .onSuccess { preview = it }
                            .onFailure { showMessage(it.userMessage("Couldn't read that copy.")) }
                        checking = false
                    }
                },
                enabled = picked != null && !checking && !bringingBack,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(54.dp),
                shape = RoundedCornerShape(4.dp),
                colors = ButtonDefaults.buttonColors(containerColor = Palette.Button, contentColor = Color.White),
            ) {
                Text(
                    if (bringingBack) "RESTORING…" else "RESTORE",
                    fontFamily = Hanken,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 15.sp,
                    letterSpacing = 1.6.sp,
                )
            }
            TextButton(onClick = viewModel::closeRestore, modifier = Modifier.fillMaxWidth()) {
                Text(if (offer.fullList) "Close" else "Not now", fontFamily = Hanken, fontSize = 15.sp, color = Palette.Ink)
            }
        }
    }

    preview?.let { dryRun ->
        ConfirmDialog(
            title = "Restore?",
            text = listOfNotNull(dryRun.question, dryRun.note).joinToString("\n\n"),
            confirmLabel = "Restore",
            onConfirm = {
                preview = null
                viewModel.bringBack(dryRun)
            },
            onDismiss = { preview = null },
            confirmColor = Palette.Button,
        )
    }
}

/** "Restored" and what it added, with a quiet Done: the same shape as the Daylio import's result. */
@Composable
private fun BringBackDone(text: String, onClose: () -> Unit) {
    Column(Modifier.fillMaxWidth().padding(start = 22.dp, end = 22.dp, bottom = 24.dp)) {
        Text(
            "Restored",
            fontFamily = Hanken,
            fontWeight = FontWeight.Light,
            fontSize = 30.sp,
            lineHeight = 36.sp,
            color = Palette.Ink,
            modifier = Modifier.padding(top = 18.dp, bottom = 12.dp),
        )
        Text(text, style = bodyStyle.copy(fontSize = 15.sp, lineHeight = 21.sp))
        Spacer(Modifier.height(16.dp))
        TextButton(onClick = onClose, modifier = Modifier.fillMaxWidth()) {
            Text("Done", fontFamily = Hanken, fontSize = 15.sp, color = Palette.Ink)
        }
    }
}

@Composable
private fun InstallRow(row: InstallBackups, now: Long, thisPhone: Boolean, selected: Boolean, onClick: () -> Unit) {
    val (title, detail) = remember(row, now) { installRowLines(row, now) }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClickLabel = "Show copies", role = Role.Button, onClick = onClick)
            .padding(vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(selected)
        Column(Modifier.weight(1f)) {
            Text(title, fontFamily = Hanken, fontSize = 18.sp, color = Palette.Ink)
            Spacer(Modifier.height(3.dp))
            Text(detail, style = noteStyle.copy(fontSize = 13.sp, fontFeatureSettings = "tnum"))
        }
        if (thisPhone) {
            Spacer(Modifier.width(8.dp))
            Text("THIS PHONE", style = labelStyle)
        }
    }
}

@Composable
private fun CopyRow(text: String, selected: Boolean, onClick: () -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(role = Role.RadioButton, onClick = onClick)
            .padding(start = 26.dp, top = 9.dp, bottom = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Dot(selected)
        Text(text, style = noteStyle.copy(fontSize = 13.sp, color = Palette.Ink, fontFeatureSettings = "tnum"), modifier = Modifier.weight(1f))
    }
}

/** The orange dot the plan sheet uses for the chosen row. */
@Composable
private fun Dot(selected: Boolean) {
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
