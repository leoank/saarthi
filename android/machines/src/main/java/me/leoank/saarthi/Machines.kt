package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.NodeInfo
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.remember

/** The Machines workspace's root (docs/design, *The phone*; ADR-0076): the machines, those up
 *  first, each with what runs on it, what is wrong or how it is set, and its load. The rest of a
 *  machine, its shells too, is on its own page, a tap away; [here] is the one that stands beside. */
@Composable
fun MachinesScreen(model: MachinesModel, here: String? = null, open: (NodeInfo) -> Unit, openShell: (Shell) -> Unit, openAccounts: () -> Unit) {
    val conn = model.conn
    val p = paint
    // A node that lives in an app is the app's, and no machine.
    val (nodes, apps) = conn.nodes.sortedWith(compareByDescending<NodeInfo> { it.connected }.thenBy { it.name }).partition { it.app.isEmpty() }
    // The shells each machine keeps, listed again as the link and the machines change, and
    // as shells open and close here; the meters every minute while the screen shows.
    WhileShown(conn.link, nodes.count { it.connected }, model.shells.size) { model.loadHeld() }
    // Known before one looks.
    LaunchedEffect(conn.link) { model.loadLatest() }
    WhileShown(conn.link, nodes.count { it.connected }) {
        while (true) {
            model.loadLatest()
            delay(60_000)
        }
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        item(key = "top") {
            val near = conn.claudeTokens.filter { it.fiveHourPct != null }.maxByOrNull { it.fiveHourPct!! }
            PageTop(near?.let { (it.fiveHourPct!! / 100).toFloat() }, near?.name.orEmpty(), openAccounts)
        }
        item(key = "head") {
            Headline(Pane.Machines, Modifier.padding(top = 25.dp, bottom = 15.dp), note = "${nodes.count { it.connected }}/${nodes.size}")
        }
        if (nodes.isEmpty()) item(key = "none") {
            Lines { Line(Modifier.step(28.dp)) { Words("No machine yet. Invite one on the hub's page: it joins by the link that you get there.", color = p.textSoft, lines = 5) } }
        }
        items(nodes, key = { it.id }) { n -> Box(if (n.id == here) Modifier.wash(p.surface) else Modifier) { MachineRow(model, n) { open(n) } } }
        if (apps.isNotEmpty()) {
            item(key = "apps") { Headline(Pane.Apps, Modifier.padding(top = 19.dp, bottom = 10.dp), note = "${apps.count { it.connected }}/${apps.size}") }
            items(apps, key = { it.id }) { n -> Box(if (n.id == here) Modifier.wash(p.surface) else Modifier) { AppRow(model, n) { open(n) } } }
        }
        // A shell this phone has open on a machine that no longer lists it: it ended, or its
        // machine went away; kept here until closed.
        val orphans = model.shells.filter { sh -> conn.nodes.none { it.id == sh.nodeId && it.connected } || sh.ended != null }
        if (orphans.isNotEmpty()) {
            item(key = "orphans") { Headline(Pane.Shells, Modifier.padding(top = 19.dp), note = "closed") }
            items(orphans, key = { "o${it.id}" }) { sh ->
                ShellLine(sh.nodeName, sh.ended ?: "its machine is off", "Close it", { model.closeShell(sh) }) { openShell(sh) }
            }
        }
    }
}

/** A machine, 88 high: its seal, what runs on it, and beside it its load over the last hour. */
@Composable
private fun MachineRow(model: MachinesModel, n: NodeInfo, open: () -> Unit) {
    val p = paint
    // Read where it is said: a number that changes makes no more than itself anew.
    val m = { model.latest[n.id].orEmpty() }
    val narrow = LocalNarrow.current
    Box(Modifier.press(onClick = open)) {
        Lines(foot = 20.dp) {
            // A measure and its number, read as one.
            Line(Modifier.step(28.dp), broad = true, end = { Measure("cpu") { m()["cpu.util_pct"] } }) { Words(n.name, color = if (n.connected) p.text else p.textSoft, strong = true) }
            if (!n.connected) {
                Line(Modifier.step(20.dp), broad = true) { Words("off, last seen ${shortAge(n.lastSeenMs)} ago", color = p.textDim) }
                return@Lines
            }
            Line(Modifier.step(20.dp), broad = true, end = { Measure("mem") { memory(m()) } }) { Words(sessionsOn(model.conn, n), color = p.textSoft) }
            Line(Modifier.step(20.dp), broad = true, end = {
                val busy = { model.busy[n.id].orEmpty() }
                val there by remember(n.id) { derivedStateOf { busy().size > 1 } }
                if (there) Chart(busy, 100.0, Modifier.padding(end = Guide.Bearing).size(if (narrow) 64.dp else 80.dp, 16.dp).beside().semantics { contentDescription = "CPU over the last hour" })
            }) {
                val said by remember(n) { derivedStateOf {
                    val wrong = wrong(m())
                    val held = model.held[n.id].orEmpty().size
                    (wrong ?: listOfNotNull(
                        n.defaultClaudeToken.ifEmpty { "own login" },
                        if (model.keepAwake(n.id) == true) "kept awake" else null,
                        if (held > 0) "$held shell" + (if (held == 1) "" else "s") else null,
                    ).joinToString(", ")) to (wrong != null)
                } }
                Words(said.first, color = if (said.second) p.bad else p.textDim)
            }
        }
        // Its middle between the first two lines.
        Seal(n.name, 40.dp, Modifier.align(Alignment.TopStart).padding(start = Guide.Broad - 20.dp, top = 13.dp), off = !n.connected)
    }
}

/** A measure and its number, read as one. */
@Composable
private fun Measure(name: String, of: () -> Double?) {
    val now by remember { derivedStateOf { of()?.toInt() } }
    now?.let { v ->
        Row {
            Words("$name ", color = paint.textDim)
            Words("$v%")
        }
    }
}

/** An app that has a node of its own: its name, what runs there, and what the node is called. */
@Composable
private fun AppRow(model: MachinesModel, n: NodeInfo, open: () -> Unit) = Lines(Modifier.press(onClick = open), foot = 13.dp, hang = true) {
    val p = paint
    Line(Modifier.step(25.dp), sign = { GlyphSign("tool", if (n.connected) p.textSoft else p.textDim) }, end = { if (!n.connected) Words("off, last seen ${shortAge(n.lastSeenMs)} ago", color = p.textDim) }) { Words(n.appName, color = if (n.connected) p.text else p.textSoft, strong = true) }
    Line(Modifier.step(20.dp), end = { Words(sessionsOn(model.conn, n), color = p.textDim) }) { Words(n.name, color = p.textDim) }
}

/** From here on a disk, or a limit, is said in pink. */
internal const val FULL = 90.0

/** What is wrong with a machine, in a few words, by its latest sample; null when nothing is. */
internal fun wrong(m: Map<String, Double>): String? {
    val disk = ratio(m["disk.used_bytes"], m["disk.total_bytes"])
    val battery = m["battery.charge_pct"]
    return when {
        disk != null && disk >= FULL -> "disk ${disk.toInt()}% full"
        battery != null && battery < 20 && m["battery.on_power"] != 1.0 -> "battery at ${battery.toInt()}%"
        else -> null
    }
}

internal fun sessionsOn(conn: Connection, n: NodeInfo): String {
    val on = conn.sessions.filter { it.nodeId == n.id }
    val working = on.count { uniffi.saarthi_core.sessionWorking(it) }
    val many = if (on.isEmpty()) "no sessions" else "${on.size} session" + if (on.size == 1) "" else "s"
    return if (working > 0) "$many, $working working" else many
}

internal fun memory(m: Map<String, Double>): Double? = ratio(m["mem.used_bytes"], m["mem.total_bytes"])

internal fun ratio(used: Double?, total: Double?): Double? =
    if (used != null && total != null && total > 0) 100 * used / total else null

/** A shell: what it last set as its title and how it stands; a tap opens it, the cross at its end
 *  closes or ends it. */
@Composable
internal fun ShellLine(title: String, note: String, cross: String, close: () -> Unit, open: () -> Unit) = Lines(Modifier.press("Open the shell", onClick = open), foot = 19.dp) {
    ButtonLine(Modifier.step(29.dp), sign = { GlyphSign("prompt") }, buttons = { GlyphButton("close", cross, paint.textDim, before = 12.dp, onClick = close) }) {
        Row {
            Words(title, Modifier.weight(1f).alignByBaseline())
            Words(note, Modifier.padding(start = 8.dp).alignByBaseline(), color = paint.textDim)
        }
    }
}
