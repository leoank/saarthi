package me.leoank.saarthi

import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlin.math.abs

/** The app's parts, each one tap away on the bar (ADR-0068, 0102). */
enum class Workspace(val label: String, val glyph: String) {
    Agents("agents", "◆"),
    Yajna("yajna", "▤"),
    Machines("machines", "❯_"),
    /** Settings, history, and nitya once it has anything to show. */
    More("more", "…"),
}

/** The tabs (docs/design, *Tabs*): four words, the current one bold over the lit leaf of the
 *  page's lower border. What needs the owner is counted on *agents* while another tab is in
 *  front, and a tap on the count answers it in a sheet. [panes] marks the workspace each pane
 *  holds when the screen is split (`L`, `R`). */
@Composable
fun Tabs(
    current: Workspace,
    needsYou: Int,
    select: (Workspace) -> Unit,
    answer: () -> Unit,
    switcher: () -> Unit,
    step: (Int) -> Unit,
    hold: (Workspace) -> Unit,
    panes: Map<Workspace, String> = emptyMap(),
) = FootLine {
    val p = paint
    Column {
        Hairline()
        // From the border's first leaf to its last, a quarter each, so that a word stands over the
        // leaf in the middle of its quarter.
        Row(Modifier.fillMaxWidth().height(49.dp * grown).barGestures(switcher, step).padding(horizontal = 16.dp)) {
            for (w in Workspace.entries) {
                val on = w == current
                Box(
                    contentAlignment = Alignment.TopCenter,
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .semantics { selected = on }
                        .combinedClickable(remember { MutableInteractionSource() }, indication = null, role = Role.Tab, onLongClick = { hold(w) }) { select(w) },
                ) {
                    Row(Modifier.padding(top = 12.dp * grown)) {
                        Words(w.label, color = if (on) p.text else p.textDim, strong = on)
                        panes[w]?.let { Words(" $it", color = p.textDim) }
                        if (w == Workspace.Agents && !on && needsYou > 0) {
                            Words(" $needsYou ", Modifier.press("Answer what needs you", onClick = answer), color = p.attention, strong = true)
                        }
                    }
                }
            }
        }
    }
}

/** What a finger does along the foot of the page (ADR-0076): a drag up opens the switcher, a
 *  sideways swipe steps to the previous (right) or next (left) open thing. On the tabs, and in a
 *  session, which has none, on the line under its prompt. */
fun Modifier.barGestures(switcher: () -> Unit, step: (Int) -> Unit): Modifier = pointerInput(Unit) {
    val far = 48.dp.toPx()
    val up = 28.dp.toPx()
    var dx = 0f
    var dy = 0f
    detectDragGestures(
        onDragStart = { dx = 0f; dy = 0f },
        onDragEnd = {
            when {
                -dy > up && -dy > abs(dx) -> switcher()
                abs(dx) > far -> step(if (dx < 0) 1 else -1)
            }
        },
    ) { change, drag ->
        change.consume()
        dx += drag.x
        dy += drag.y
    }
}

/** What has no tab of its own. */
@Composable
fun MoreScreen(settings: () -> Unit, history: () -> Unit) = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
    Lines(foot = 15.dp) { Line(Modifier.step(34.dp)) { Wordmark(Modifier.padding(start = Guide.Bearing)) } }
    Hairline(Modifier.padding(top = 5.dp, bottom = 5.dp))
    Act("settings", "hubs, themes, keys", leads = true, hang = false, onClick = settings)
    Act("earlier sessions", "by project", leads = true, hang = false, onClick = history)
    Act("nitya", "nothing here yet", enabled = false, hang = false) {}
}
