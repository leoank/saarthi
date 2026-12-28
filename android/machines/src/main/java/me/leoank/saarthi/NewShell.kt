package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.NodeInfo

/** A shell to be opened: on the machine that is looked at, or else on one chosen in the sheet, the
 *  last one first. */
class NewShell(val model: MachinesModel, val open: (Shell) -> Unit) {
    private val prefs = model.conn.prefs
    private var last by mutableStateOf(prefs.getString("last_shell", "").orEmpty())

    @Composable
    fun deed(here: String? = null): Deed {
        val nodes = model.conn.nodes.filter { it.connected && it.terminal && (it.app.isEmpty() || it.id == here) && (here == null || it.id == here) }.sortedBy { it.name }
        val node = nodes.firstOrNull { it.id == last } ?: nodes.firstOrNull()
        return remember(nodes, node, here) { Deed(
            "shell" + here.orEmpty(), Pane.NewShell, "Open a shell", deep = if (here != null) 1 else 0, enabled = node != null,
            note = { if (node != null) On(node.name) else Words(if (here != null) "it takes none" else "no machine", color = paint.textDim) },
        ) { r -> if (node != null) Form(nodes, node, here != null, r) } }
    }

    @Composable
    private fun ColumnScope.Form(nodes: List<NodeInfo>, node: NodeInfo, fixed: Boolean, r: Rising) {
        var choosing by remember { mutableStateOf(false) }
        val held = model.held[node.id].orEmpty()
        fun go(shell: Shell) {
            last = node.id
            prefs.edit().putString("last_shell", node.id).apply()
            r.close()
            open(shell)
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            if (!fixed) Pick("machine", "machine", node.name, seal = node.name) { choosing = true }
            if (held.isNotEmpty()) {
                // What runs there already can be gone on with, from here or from the machine itself.
                Headline(Pane.Shells, Modifier.padding(top = 27.dp, bottom = 6.dp), english = "or one that runs", note = "${held.size}")
                for (info in held) Act(info.title.ifEmpty { "shell ${info.id.take(6)}" }, shortAge(info.startedMs), icon = "prompt") { go(model.attach(node, info)) }
            }
            Lines(foot = 25.dp) { Line(Modifier.step(29.dp)) { Words("It goes on when you leave it, until you end it.", color = paint.textDim, lines = 2) } }
        }
        Ends("open it", "on ${node.name}") { go(model.newShell(node)) }
        if (choosing) ChoiceSheet(Pane.Machines, "on which machine", nodes.map { Triple(it.id, it.name, "") }, node.id, { choosing = false }) { last = it }
    }
}
