package me.leoank.saarthi

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** A key the terminal's key bar can hold (phase PHS-20261117-f22kxe item 11): what it shows,
 *  its name in the editor, and what it sends; Ctrl and Alt send nothing themselves but are
 *  held for the next key. */
data class BarKey(val id: String, val label: String, val name: String, val sends: String = "")

object KeyBar {
    const val CTRL = "ctrl"
    const val ALT = "alt"

    /** Every key the bar can hold, in the editor's order. */
    val all = listOf(
        BarKey("esc", "Esc", "Escape", "\u001b"),
        BarKey("tab", "Tab", "Tab", "\t"),
        BarKey("stab", "⇤", "Shift-Tab", "\u001b[Z"),
        BarKey(CTRL, "Ctrl", "Ctrl, held for the next key"),
        BarKey(ALT, "Alt", "Alt, held for the next key"),
        BarKey("left", "←", "Left", "\u001b[D"),
        BarKey("up", "↑", "Up", "\u001b[A"),
        BarKey("down", "↓", "Down", "\u001b[B"),
        BarKey("right", "→", "Right", "\u001b[C"),
        BarKey("ctrl_c", "^C", "Interrupt (Ctrl-C)", "\u0003"),
        BarKey("ctrl_d", "^D", "End of input (Ctrl-D)", "\u0004"),
        BarKey("ctrl_z", "^Z", "Suspend (Ctrl-Z)", "\u001a"),
        BarKey("ctrl_l", "^L", "Clear (Ctrl-L)", "\u000c"),
        BarKey("ctrl_r", "^R", "Search history (Ctrl-R)", "\u0012"),
        BarKey("enter", "⏎", "Enter", "\r"),
        BarKey("home", "Home", "Home", "\u001b[H"),
        BarKey("end", "End", "End", "\u001b[F"),
        BarKey("pgup", "PgUp", "Page up", "\u001b[5~"),
        BarKey("pgdn", "PgDn", "Page down", "\u001b[6~"),
        BarKey("del", "Del", "Delete", "\u001b[3~"),
        BarKey("pipe", "|", "Pipe", "|"),
        BarKey("tilde", "~", "Tilde", "~"),
        BarKey("slash", "/", "Slash", "/"),
        BarKey("dash", "-", "Dash", "-"),
    )
    private val byId = all.associateBy { it.id }

    /** The bar before it is edited: the keys a phone keyboard lacks most. */
    val default = listOf("esc", "tab", CTRL, "left", "up", "down", "right", "ctrl_c")

    /** The saved bar's keys; ids no longer known are dropped. */
    fun keys(ids: List<String>): List<BarKey> = ids.mapNotNull { byId[it] }
}

/** The keys under a shell, on a ledge of their own: they scroll where they do not fit. One that is held for
 *  the next is bright. */
@Composable
fun KeyBarRow(keys: List<BarKey>, held: Set<String>, press: (BarKey) -> Unit) {
    val p = paint
    Row(
        Modifier.fillMaxWidth().height(48.dp).stands(p.ruleStrong).drawBehind {
            drawRect(p.surface)
            drawRect(p.textSoft, size = Size(size.width, 1.dp.toPx()))
        }.horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        for (k in keys) Box(Modifier.fillMaxHeight().widthIn(min = 42.dp).press(k.name, enabled = true) { press(k) }.padding(horizontal = 10.dp), contentAlignment = Alignment.Center) {
            Words(k.label.lowercase().replace("^c", "^C"), color = if (k.id in held) p.text else p.textSoft, strong = k.id in held)
        }
    }
}

/** Which keys stand there and in what order, and those that do not yet. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun KeyBarEditor(ids: List<String>, change: (List<String>) -> Unit, dismiss: () -> Unit) = Sheet(dismiss) {
    val p = paint
    val keys = KeyBar.keys(ids)
    val rest = KeyBar.all.filter { it.id !in ids }
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Headline(Pane.Shells, Modifier.padding(top = 34.dp, bottom = 10.dp), english = "keys over the keyboard", note = "${keys.size}")
        keys.forEachIndexed { i, k ->
            fun move(by: Int) = change(keys.map { it.id }.toMutableList().apply { add(i + by, removeAt(i)) })
            Lines(foot = 11.dp) {
                ButtonLine(Modifier.step(25.dp), sign = null, buttons = {
                    Row {
                        GlyphButton("up", "Move ${k.name} to the left", if (i > 0) p.textSoft else p.rule, before = 12.dp, after = 12.dp, enabled = i > 0) { move(-1) }
                        GlyphButton("down", "Move ${k.name} to the right", if (i < keys.lastIndex) p.textSoft else p.rule, before = 12.dp, after = 12.dp, enabled = i < keys.lastIndex) { move(1) }
                        GlyphButton("close", "Take ${k.name} out", p.textDim, before = 12.dp) { change(keys.map { it.id } - k.id) }
                    }
                }) {
                    Row {
                        Words(k.label, Modifier.width(48.dp * grown))
                        Words(k.name, color = p.textSoft)
                    }
                }
            }
        }
        if (rest.isNotEmpty()) {
            Hairline(Modifier.padding(top = 12.dp))
            Lines { Line(Modifier.step(33.dp)) { Words("a tap adds one at the end", color = p.textDim) } }
            FlowRow(Modifier.padding(horizontal = Guide.Margin - 12.dp)) {
                for (k in rest) Words(k.label, Modifier.press("Add ${k.name}") { change(keys.map { it.id } + k.id) }.padding(horizontal = 12.dp, vertical = 14.dp))
            }
        }
        Acts(Modifier.padding(top = 8.dp, bottom = 16.dp)) { Ask("as they were at first", enabled = ids != KeyBar.default) { change(KeyBar.default) } }
    }
}
