package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.ShellInfo

/** The Machines workspace's root (ADR-0076): a card per machine, those up first. A card says
 *  at a glance whether the machine is up and how it is doing (CPU, memory, disk and battery
 *  from its latest health sample), what runs on it, the account its sessions start under and
 *  whether it is kept awake, and holds its shells (ADR-0078), each once, marked when it is
 *  open on this phone; then a new shell and its health over time. A machine that is off is
 *  one line. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MachinesScreen(model: MachinesModel, openShell: (Shell) -> Unit, newShell: (NodeInfo) -> Unit, openHealth: (NodeInfo) -> Unit) {
    val conn = model.conn
    val nodes = conn.nodes.sortedWith(compareByDescending<NodeInfo> { it.connected }.thenBy { it.name })
    // The shells each machine keeps, listed again as the link and the machines change, and
    // as shells open and close here; the meters every minute while the screen shows.
    LaunchedEffect(conn.link, nodes.count { it.connected }, model.shells.size) { model.loadHeld() }
    LaunchedEffect(conn.link, nodes.count { it.connected }) {
        while (true) {
            model.loadLatest()
            delay(60_000)
        }
    }
    var ending by remember { mutableStateOf<Pair<NodeInfo, ShellInfo>?>(null) }
    Scaffold(
        topBar = {
            TopAppBar(title = {
                val up = nodes.count { it.connected }
                val shells = model.held.values.sumOf { it.size }
                PromptLine(
                    conn.hubName, "~/machines",
                    "● $up/${nodes.size} up · $shells ${if (shells == 1) "shell" else "shells"}",
                    tailnet = conn.tailnet,
                )
            })
        },
    ) { padding ->
        LazyColumn(
            Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            if (nodes.isEmpty()) {
                item { Empty("No machines yet", "Start saarthi-node on a machine with this hub's address and a node token.") }
            }
            items(nodes, key = { it.id }) { n ->
                if (n.connected) {
                    MachineCard(model, n, openShell, newShell, openHealth, end = { ending = n to it })
                } else {
                    OfflineRow(n, openHealth)
                }
            }
            // A shell this phone has open on a machine that no longer lists it: it ended, or its
            // machine went away; kept here until closed, as before.
            val orphans = model.shells.filter { sh -> nodes.none { it.id == sh.nodeId && it.connected } || sh.ended != null }
            if (orphans.isNotEmpty()) {
                item(key = "orphans") { SectionTitle("closed shells", count = orphans.size) }
                items(orphans, key = { "o${it.id}" }) { sh ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth().clickable { openShell(sh) }.padding(vertical = 4.dp),
                    ) {
                        Text("❯_", color = Flame.Dim, fontFamily = Mono, fontSize = 12.sp)
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text(sh.nodeName, fontFamily = Mono, fontSize = 13.sp, color = Flame.Soft)
                            Text(sh.ended ?: "its machine is off", style = MonoMeta, color = Flame.Dim, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        IconButton(onClick = { model.closeShell(sh) }) { Icon(Icons.Filled.Close, "Close the shell on ${sh.nodeName}", tint = Flame.Dim) }
                    }
                }
            }
        }
    }
    ending?.let { (n, info) ->
        AlertDialog(
            onDismissRequest = { ending = null },
            title = { Text("End this shell?") },
            text = { Text("${info.title.ifEmpty { "The shell" }} on ${n.name} is killed, with whatever runs in it, for every client attached.") },
            confirmButton = {
                TextButton(onClick = {
                    ending = null
                    model.shells.filter { it.nodeId == n.id && it.shellId == info.id }.forEach(model::closeShell)
                    model.killShell(n.id, info.id)
                }) { Text("End it") }
            },
            dismissButton = { TextButton(onClick = { ending = null }) { Text("Keep it") } },
        )
    }
}

private val CARD = RoundedCornerShape(8.dp)

/** A machine that is up, as a card: its head, meters, facts, shells and actions. */
@Composable
private fun MachineCard(
    model: MachinesModel,
    n: NodeInfo,
    openShell: (Shell) -> Unit,
    newShell: (NodeInfo) -> Unit,
    openHealth: (NodeInfo) -> Unit,
    end: (ShellInfo) -> Unit,
) {
    val conn = model.conn
    val m = model.latest[n.id].orEmpty()
    Column(
        Modifier
            .fillMaxWidth()
            .clip(CARD)
            .background(Flame.S1)
            .border(1.dp, Flame.Line, CARD)
            .padding(horizontal = 14.dp, vertical = 12.dp),
    ) {
        // Head: up, its name, how its link came, its version.
        Row(verticalAlignment = Alignment.CenterVertically) {
            StatusDot(true)
            Spacer(Modifier.width(8.dp))
            Text(n.name, fontFamily = Mono, fontWeight = FontWeight.SemiBold, fontSize = 16.sp, color = Flame.Text, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.widthIn(max = 180.dp))
            Spacer(Modifier.width(8.dp))
            NetTag(n.tailnet)
            Spacer(Modifier.weight(1f))
            Text("v${n.version}", style = MonoMeta, color = Flame.Dim)
        }

        // Meters, from its latest health sample.
        val meters = listOfNotNull(
            m["cpu.util_pct"]?.let { "cpu" to it },
            ratio(m["mem.used_bytes"], m["mem.total_bytes"])?.let { "mem" to it },
            ratio(m["disk.used_bytes"], m["disk.total_bytes"])?.let { "disk" to it },
            m["battery.charge_pct"]?.let { "bat" to it },
        )
        if (meters.isNotEmpty()) {
            Row(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                for ((name, pct) in meters) Meter(name, pct, Modifier.weight(1f), low = name == "bat")
            }
        }

        // Facts: what runs, the account, keep-awake.
        val sessions = conn.sessions.filter { it.nodeId == n.id }
        val working = sessions.count { it.busy }
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            modifier = Modifier.fillMaxWidth().padding(top = 12.dp),
        ) {
            Text(
                when {
                    sessions.isEmpty() -> "no sessions"
                    working > 0 -> "${sessions.size} ${if (sessions.size == 1) "session" else "sessions"} · $working working"
                    else -> "${sessions.size} ${if (sessions.size == 1) "session" else "sessions"}"
                },
                style = MonoMeta,
                color = if (working > 0) Flame.Core else Flame.Soft,
                modifier = Modifier.weight(1f),
            )
            if (conn.claudeTokens.isNotEmpty()) AccountPick(n, conn)
            KeepAwake(model.keepAwake(n.id)) { model.setKeepAwake(n.id, it) }
        }

        // Its shells, each once: a tap attaches, or comes back to the one open here.
        val held = model.held[n.id].orEmpty()
        if (held.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            Box(Modifier.fillMaxWidth().height(1.dp).background(Flame.Line))
            for (info in held) {
                val here = model.shells.any { it.nodeId == n.id && it.shellId == info.id && it.ended == null }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth().clickable { openShell(model.attach(n, info)) }.padding(top = 6.dp),
                ) {
                    Text("❯_", fontFamily = Mono, fontSize = 12.sp, color = Flame.Machines)
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(info.title.ifEmpty { "shell ${info.id.take(6)}" }, fontFamily = Mono, fontSize = 13.sp, color = Flame.Text, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(
                            listOfNotNull(
                                if (here) "open here" else null,
                                relative(info.startedMs),
                                when (val c = info.clients.toInt()) {
                                    0 -> "detached"
                                    1 -> "1 attached"
                                    else -> "$c attached"
                                },
                            ).joinToString(" · "),
                            style = MonoMeta,
                            color = if (here) Flame.Machines else Flame.Dim,
                        )
                    }
                    IconButton(onClick = { end(info) }) { Icon(Icons.Filled.Close, "End this shell", tint = Flame.Dim) }
                }
            }
        }

        // Actions.
        Row(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (n.terminal) {
                CardButton("❯_ new shell", Flame.Machines, primary = true, modifier = Modifier.weight(1f)) { newShell(n) }
            }
            CardButton("∿ health", Flame.Soft, primary = false, modifier = if (n.terminal) Modifier else Modifier.weight(1f)) { openHealth(n) }
        }
    }
}

/** A machine that is off: one line, when it was last seen, and its health over time. */
@Composable
private fun OfflineRow(n: NodeInfo, openHealth: (NodeInfo) -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(CARD)
            .border(1.dp, Flame.Line, CARD)
            .clickable { openHealth(n) }
            .padding(horizontal = 14.dp, vertical = 10.dp),
    ) {
        StatusDot(false)
        Spacer(Modifier.width(8.dp))
        Text(n.name, fontFamily = Mono, fontSize = 14.sp, color = Flame.Dim, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        Text("off · seen ${relative(n.lastSeenMs)}", style = MonoMeta, color = Flame.Dim)
        Text("  ∿", fontFamily = Mono, fontSize = 13.sp, color = Flame.Dim)
    }
}

private fun ratio(used: Double?, total: Double?): Double? =
    if (used != null && total != null && total > 0) 100 * used / total else null

/** A metric as a short labeled bar: `cpu 23%` over a thin track, amber past 70%, red past 90%
 *  (or, for a battery, under 20%). */
@Composable
private fun Meter(name: String, pct: Double, modifier: Modifier, low: Boolean = false) {
    val color = when {
        low && pct < 20 -> Flame.Bad
        !low && pct >= 90 -> Flame.Bad
        !low && pct >= 70 -> Flame.Hot
        else -> Flame.Machines
    }
    Column(modifier.semantics { contentDescription = "$name ${pct.toInt()} percent" }) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(name, style = MonoMeta, color = Flame.Dim, modifier = Modifier.weight(1f))
            Text("${pct.toInt()}%", style = MonoMeta, color = Flame.Text)
        }
        Spacer(Modifier.height(4.dp))
        Box(Modifier.fillMaxWidth().height(3.dp).clip(RoundedCornerShape(2.dp)).background(Flame.S3)) {
            Box(Modifier.fillMaxWidth((pct / 100).toFloat().coerceIn(0f, 1f)).height(3.dp).background(color))
        }
    }
}

/** The account sessions started here run under when none is picked (ADR-0039). */
@Composable
private fun AccountPick(n: NodeInfo, conn: Connection) {
    Box {
        var picking by remember { mutableStateOf(false) }
        Text(
            "account ${n.defaultClaudeToken.ifEmpty { "own login" }} ▾",
            style = MonoMeta,
            color = Flame.Soft,
            maxLines = 1,
            modifier = Modifier
                .clip(RoundedCornerShape(4.dp))
                .clickable { picking = true }
                .semantics { contentDescription = "Default Claude account: ${n.defaultClaudeToken.ifEmpty { "its own login" }}" }
                .heightIn(min = 28.dp)
                .padding(horizontal = 6.dp, vertical = 6.dp),
        )
        DropdownMenu(expanded = picking, onDismissRequest = { picking = false }) {
            Text("Sessions here start under", style = MonoMeta, color = Flame.Dim, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
            val choices = listOf("" to "${n.name}'s own login") + conn.claudeTokens.map { it.name to it.name }
            for ((name, label) in choices) {
                DropdownMenuItem(
                    text = { Text(label, color = if (name == n.defaultClaudeToken) Flame.Blue else Flame.Text) },
                    onClick = { picking = false; conn.setDefaultClaudeToken(n.id, name) },
                )
            }
        }
    }
}

/** Keep-awake (ADR-0031) as a small switch, lit when on; shown off until the node's first
 *  sample says otherwise. (◉ and ○: JetBrains Mono has no sun or moon.) */
@Composable
private fun KeepAwake(on: Boolean?, set: (Boolean) -> Unit) {
    val lit = on == true
    Text(
        if (lit) "◉ kept awake" else "○ may sleep",
        style = MonoMeta,
        color = if (lit) Flame.Hot else Flame.Dim,
        maxLines = 1,
        modifier = Modifier
            .clip(RoundedCornerShape(4.dp))
            .background(if (lit) Flame.soft(Flame.Hot, 0.12f) else Color.Transparent)
            .border(1.dp, if (lit) Flame.soft(Flame.Hot, 0.45f) else Flame.Line, RoundedCornerShape(4.dp))
            .clickable { set(!lit) }
            .semantics { contentDescription = if (lit) "Keep awake is on; tap to let it sleep" else "Keep awake is off; tap to keep it awake while a session works" }
            .heightIn(min = 28.dp)
            .padding(horizontal = 8.dp, vertical = 6.dp),
    )
}

/** A card's action: the primary one filled in the workspace's colour, the other quiet. */
@Composable
private fun CardButton(label: String, color: Color, primary: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .clip(RoundedCornerShape(6.dp))
            .background(if (primary) Flame.soft(color, 0.16f) else Flame.S2)
            .border(1.dp, if (primary) Flame.soft(color, 0.5f) else Flame.LineStrong, RoundedCornerShape(6.dp))
            .clickable(onClick = onClick)
            .heightIn(min = 36.dp)
            .padding(horizontal = 14.dp),
    ) {
        Text(label, fontFamily = Mono, fontSize = 13.sp, color = color)
    }
}
