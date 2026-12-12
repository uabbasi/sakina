package io.abbasi.daybook.mood.ui

import io.abbasi.daybook.ui.StillAction
import io.abbasi.daybook.ui.StillButtonKind
import io.abbasi.daybook.ui.StillDialog
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.abbasi.daybook.mood.MoodPrefs
import io.abbasi.daybook.mood.MoodViewModel
import io.abbasi.daybook.shared.resources.Res
import org.jetbrains.compose.resources.ExperimentalResourceApi

/** The line shown on every phone but the owner's, under the Mood switch (§3.13). */
const val MOOD_PRIVACY_LINE =
    "Mood entries, activities and notes are backed up to your home server with your fasts. The server administrator can read them."

/**
 * Settings → Mood (§3.13): the switch, the privacy line where it applies, and with mood on the colors, "Show
 * groups" and [importRow] (Android's "Bring in Daylio history"). The app puts it in its own card after Fasting
 * schedule, and only on installs where mood may show.
 */
@Composable
fun MoodSettingsCard(
    prefs: MoodPrefs,
    viewModel: MoodViewModel,
    showPrivacyLine: Boolean,
    /** "Goals · 4 active ›", opening Settings → Mood → Goals ([GoalsScreen]). */
    activeGoals: Int = 0,
    onOpenGoals: (() -> Unit)? = null,
    importRow: (@Composable () -> Unit)? = null,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SwitchRow("Mood", "Adds a Mood tab and your daily entries.", prefs.enabled, viewModel::setEnabled)
        if (showPrivacyLine) Text(MOOD_PRIVACY_LINE, color = SETTINGS_MUTED, style = MaterialTheme.typography.bodySmall)
        if (prefs.enabled) {
            Text("Colors", color = Mist.Ink, fontWeight = FontWeight.SemiBold)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PaletteChoice("Mist", MoodPrefs.MIST, prefs.palette, viewModel::setPalette, Modifier.weight(1f))
                PaletteChoice("Soft color", MoodPrefs.SOFT, prefs.palette, viewModel::setPalette, Modifier.weight(1f))
            }
            SwitchRow("Show groups", "Activities sit under their group names.", prefs.showGroups, viewModel::setShowGroups)
            onOpenGoals?.let { GoalsRow(activeGoals, it) }
            importRow?.invoke()
        }
    }
}

// Was #7D8A94 (3.0:1 on the page); the mood palette's muted is 4.9:1.
internal val SETTINGS_MUTED = Mist.Muted

@Composable
private fun SwitchRow(title: String, detail: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, color = Mist.Ink, fontWeight = FontWeight.SemiBold)
            Text(detail, color = SETTINGS_MUTED, style = MaterialTheme.typography.bodySmall)
        }
        Switch(checked = checked, onCheckedChange = null, colors = settingsSwitchColors())
    }
}

@Composable
internal fun settingsSwitchColors() = SwitchDefaults.colors(
    checkedThumbColor = Color.White,
    checkedTrackColor = Mist.Button,
    uncheckedThumbColor = SETTINGS_MUTED,
    uncheckedTrackColor = Mist.Pending,
    uncheckedBorderColor = Color.Transparent,
)

/** A palette as its five squares and its name; the chosen one has an ink ring. */
@Composable
private fun PaletteChoice(label: String, value: String, current: String, onPick: (String) -> Unit, modifier: Modifier) {
    val chosen = value == current
    val shape = RoundedCornerShape(10.dp)
    Column(
        modifier
            .clip(shape)
            .border(if (chosen) 1.5.dp else 1.dp, if (chosen) Mist.Ink else Mist.Rule, shape)
            .selectable(selected = chosen, role = Role.RadioButton) { onPick(value) }
            .padding(10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            (5 downTo 1).forEach { MoodSquare(moodColor(it, value), 12.dp) }
        }
        Spacer(Modifier.height(6.dp))
        Text(label, color = Mist.Ink, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
    }
}

/**
 * The icons' notice for About: one line, and the Apache-2.0 text behind a tap. The text is the one tools/icons.py
 * wrote beside the icons.
 */
@OptIn(ExperimentalResourceApi::class)
@Composable
fun IconNotice(modifier: Modifier = Modifier) {
    var showing by remember { mutableStateOf(false) }
    Text(
        "Icons: Material Symbols Rounded, Apache License 2.0", // shown on every install, so it names no hidden feature
        color = SETTINGS_MUTED,
        style = MaterialTheme.typography.bodySmall,
        textAlign = TextAlign.Center,
        modifier = modifier.fillMaxWidth().clickable(onClickLabel = "Show license") { showing = true }.padding(vertical = 8.dp),
    )
    if (showing) {
        var text by remember { mutableStateOf("") }
        LaunchedEffect(Unit) { text = Res.readBytes("files/icon-notice.txt").decodeToString() }
        StillDialog(
            title = "Icons",
            onDismiss = { showing = false },
            confirm = StillAction("Close", { showing = false }, StillButtonKind.Primary),
            dismiss = null,
        ) {
            Text(
                text,
                style = MaterialTheme.typography.bodySmall,
                color = Mist.Ink,
                modifier = Modifier.heightIn(max = 360.dp).verticalScroll(rememberScrollState()),
            )
        }
    }
}
