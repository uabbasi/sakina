package org.myfastingapp.app.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import io.abbasi.daybook.mood.Goal
import io.abbasi.daybook.mood.GoalLine
import io.abbasi.daybook.mood.GoalToday
import io.abbasi.daybook.mood.activityIcon
import kotlinx.datetime.LocalDate
import org.jetbrains.compose.resources.painterResource

// Today's goals (MOOD_SPEC §3.9, option A "Quiet line"): one 18 dp line under the phase line, and the sheet it opens.
// Discs fill only from mood entries, so nothing here is a toggle. No orange.

/** A disc per goal due today, then "N OF M" (or the one goal's name) and the chevron the YOUR PLAN line has. */
@Composable
internal fun GoalsLine(line: GoalLine, onClick: () -> Unit) {
    Row(
        Modifier
            .height(18.dp)
            .clickable(onClickLabel = "Open goals", onClick = onClick)
            .clearAndSetSemantics {
                contentDescription = "Goals: ${line.done} of ${line.goals.size} done today. " +
                    line.goals.joinToString { "${it.name}, ${if (it.done) "done" else "not yet"}" }
            },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        line.goals.forEach {
            // The review found a 12 dp glyph unreadable here; 14 dp fits the 18 dp disc with no extra height.
            GoalDisc(it, disc = 18.dp, glyph = 14.dp)
            Spacer(Modifier.width(6.dp))
        }
        Spacer(Modifier.width(4.dp))
        // One label line is 18.6 dp; 1.25 em keeps it in the 18 dp row.
        FitText(line.label, labelStyle.copy(lineHeight = 1.25.em), Modifier.weight(1f, fill = false))
        Spacer(Modifier.width(2.dp))
        Icon(Icons.Outlined.KeyboardArrowDown, contentDescription = null, tint = Palette.Muted, modifier = Modifier.size(16.dp))
    }
}

/** Filled ink with a background-coloured icon once done (a weekly or monthly goal: once met), else a pale ring. */
@Composable
private fun GoalDisc(goal: GoalToday, disc: Dp, glyph: Dp) {
    val tint = if (goal.done) Palette.Background else Palette.Muted
    Box(
        Modifier
            .size(disc)
            .clip(CircleShape)
            .then(if (goal.done) Modifier.background(Palette.Ink) else Modifier.border(1.dp, Palette.Completed, CircleShape)),
        contentAlignment = Alignment.Center,
    ) {
        val icon = activityIcon(goal.icon)
        if (icon != null) {
            Image(painterResource(icon), contentDescription = null, colorFilter = ColorFilter.tint(tint), modifier = Modifier.size(glyph))
        } else {
            // A monogram, as the entry sheet draws an activity with no icon.
            val size = with(LocalDensity.current) { (glyph * 0.8f).toSp() }
            BasicText(goal.name.trim().take(1).uppercase(), style = TextStyle(fontFamily = Hanken, fontSize = size, fontWeight = FontWeight.Medium, color = tint))
        }
    }
}

/** The line's sheet: every goal on Today with its count this week (this month, for a monthly goal). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun GoalsSheet(goals: List<GoalToday>, today: LocalDate, onDismiss: () -> Unit) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = sheetState, containerColor = Palette.Background) {
        Column(
            Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 22.dp),
        ) {
            Row(Modifier.fillMaxWidth().padding(bottom = 8.dp)) {
                FitText("GOALS · ${today.dayOfWeek.name}", labelStyle, Modifier.weight(1f))
                FitText(if (goals.all { it.goal.repeat == Goal.MONTHLY }) "THIS MONTH" else "THIS WEEK", labelStyle)
            }
            Rule()
            goals.forEach { goal ->
                Row(
                    Modifier
                        .fillMaxWidth()
                        .padding(vertical = 12.dp)
                        .clearAndSetSemantics {
                            contentDescription = "${goal.name}, ${if (goal.done) "done" else if (goal.due) "not yet" else "not due today"}, ${goal.count}"
                        },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GoalDisc(goal, disc = 24.dp, glyph = 16.dp)
                    Spacer(Modifier.width(14.dp))
                    FitText(goal.name, TextStyle(fontFamily = Hanken, fontSize = 15.sp, color = Palette.Ink), Modifier.weight(1f))
                    Spacer(Modifier.width(14.dp))
                    FitText(goal.count, TextStyle(fontFamily = Hanken, fontSize = 13.sp, fontFeatureSettings = "tnum", color = Palette.Muted))
                }
                Rule()
            }
            FitText(
                "Counted from your mood entries.",
                TextStyle(fontFamily = Hanken, fontSize = 13.sp, color = Palette.Muted),
                Modifier.padding(top = 10.dp, bottom = 12.dp),
            )
        }
    }
}
