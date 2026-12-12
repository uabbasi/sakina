package io.abbasi.daybook.ui

import androidx.compose.foundation.border
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.abbasi.daybook.mood.ui.FitText
import io.abbasi.daybook.mood.ui.Mist
import io.abbasi.daybook.mood.ui.moodType
import io.abbasi.daybook.mood.ui.paperGrain

// The buttons and dialogs of Daybook, drawn the way its screens are: mist surfaces, square 4 dp corners, tracked
// capitals on the buttons, Hanken Light titles. Settings, every confirm and every form dialog use these, so editing a
// fast, deleting one and backing up all read as the same app as Today.

/** How a [StillButton] looks: the one main action, a second action beside it, a quiet one, or a destructive one. */
enum class StillButtonKind { Primary, Secondary, Quiet, Danger }

/**
 * A button: square corners, the label in tracked capitals that shrinks before it wraps, at least 48 dp high. [Danger] is
 * red with white text (6.4:1), for every delete; [Primary] the ink-slate fill; [Secondary] a hairline border;
 * [Quiet] text alone.
 */
@Composable
fun StillButton(
    label: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    kind: StillButtonKind = StillButtonKind.Primary,
    enabled: Boolean = true,
    height: Dp = 48.dp,
    /** The label's colour where the kind's own isn't wanted: red text on a [StillButtonKind.Secondary] delete. */
    ink: Color? = null,
) {
    val shape = RoundedCornerShape(4.dp)
    val fill = when (kind) {
        StillButtonKind.Primary -> Mist.Button
        StillButtonKind.Danger -> Mist.Danger
        else -> Color.Transparent
    }
    val labelInk = ink ?: if (kind == StillButtonKind.Primary || kind == StillButtonKind.Danger) Color.White else Mist.Ink
    Box(
        modifier
            .heightIn(min = height)
            .alpha(if (enabled) 1f else 0.45f)
            .clip(shape)
            .background(fill)
            .then(if (kind == StillButtonKind.Secondary) Modifier.border(1.dp, Mist.Rule, shape) else Modifier)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        FitText(
            AnnotatedString(label.uppercase()),
            moodType().text(14.sp, labelInk, FontWeight.SemiBold).copy(letterSpacing = 1.4.sp),
            // Shown in capitals, but a screen reader and a test see the label as written ("Save", not "SAVE").
            Modifier.padding(horizontal = 14.dp, vertical = 12.dp).clearAndSetSemantics { text = AnnotatedString(label) },
        )
    }
}

/** What a [StillDialog]'s button says and does. */
class StillAction(
    val label: String,
    val onClick: () -> Unit,
    val kind: StillButtonKind = StillButtonKind.Primary,
    val enabled: Boolean = true,
)

/**
 * A dialog on a mist card with its paper grain: the title in Hanken Light, [content] (scrollable, so it holds at font
 * scale 1.3), then the buttons side by side, [dismiss] left and [confirm] right. Delete confirms pass a
 * [StillButtonKind.Danger] [confirm].
 */
@Composable
fun StillDialog(
    title: String,
    onDismiss: () -> Unit,
    confirm: StillAction?,
    dismiss: StillAction? = StillAction("Cancel", onDismiss, StillButtonKind.Quiet),
    content: @Composable ColumnScope.() -> Unit,
) {
    val shape = RoundedCornerShape(6.dp)
    val type = moodType()
    Dialog(onDismissRequest = onDismiss, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Column(
            Modifier
                .padding(horizontal = 22.dp)
                .fillMaxWidth()
                .clip(shape)
                .background(Mist.Background)
                .paperGrain()
                .border(1.dp, Mist.Rule, shape)
                .padding(horizontal = 22.dp, vertical = 20.dp),
        ) {
            BasicText(title, style = type.title.copy(fontSize = 26.sp, lineHeight = 31.sp))
            Spacer(Modifier.height(12.dp))
            Column(
                Modifier.weight(1f, fill = false).heightIn(max = 480.dp).verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                content = content,
            )
            if (confirm != null || dismiss != null) {
                Spacer(Modifier.height(18.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    dismiss?.let { StillButton(it.label, it.onClick, Modifier.weight(1f), it.kind, it.enabled) }
                    confirm?.let { StillButton(it.label, it.onClick, Modifier.weight(1f), it.kind, it.enabled) }
                }
            }
        }
    }
}

/** A dialog's words: Hanken, muted ink, 15 sp. */
@Composable
fun StillBody(text: String, modifier: Modifier = Modifier, ink: Color = Mist.Muted) {
    BasicText(text, modifier = modifier.fillMaxWidth(), style = moodType().text(15.sp, ink).copy(lineHeight = 21.sp))
}
