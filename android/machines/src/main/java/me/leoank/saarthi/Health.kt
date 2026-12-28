package me.leoank.saarthi

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.saarthi_core.runsUnder
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.ShellInfo
import uniffi.saarthi_core.ago
import uniffi.saarthi_core.sessionWorking
import uniffi.saarthi_core.shownName

private val ranges = listOf("1h" to 1L, "6h" to 6L, "24h" to 24L)

/** How many measures a machine's page shows at first; the rest are a tap away. */
private val FIRST = listOf("cpu", "memory", "disk")

/** One line of a chart: the metric's name, its value per sample, and how to show it. A
 *  [rate] series is a count since the previous sample, charted per second between the two. */
private class Series(
    val name: String,
    val unit: String,
    val max: Double?,
    val rate: Boolean = false,
    val pick: (Map<String, Double>) -> Double?,
) {
    fun label(v: Double) = when (unit) {
        "%" -> "%.0f%%".format(v)
        "GB" -> gigabytes(v * 1_073_741_824.0)
        "MB/s" -> "%.2f MB/s".format(v)
        else -> "%.2f".format(v)
    }
}

private val series = listOf(
    Series("cpu", "%", 100.0) { it["cpu.util_pct"] },
    Series("memory", "%", 100.0) { m ->
        val used = m["mem.used_bytes"]; val total = m["mem.total_bytes"]
        if (used != null && total != null && total > 0) 100 * used / total else null
    },
    Series("gpu", "%", 100.0) { it["gpu.util_pct"] },
    Series("disk", "%", 100.0) { m ->
        val used = m["disk.used_bytes"]; val total = m["disk.total_bytes"]
        if (used != null && total != null && total > 0) 100 * used / total else null
    },
    // Only from a machine with a battery.
    Series("battery", "%", 100.0) { it["battery.charge_pct"] },
    Series("battery health", "%", 100.0) { it["battery.health_pct"] },
    Series("load, 1 min", "", null) { it["cpu.load_1m"] },
    // Bytes on all interfaces since the node's previous sample.
    Series("network in", "MB/s", null, rate = true) { it["net.rx_bytes"]?.div(1_000_000) },
    Series("network out", "MB/s", null, rate = true) { it["net.tx_bytes"]?.div(1_000_000) },
    // The account's rate limits, from the usage endpoint when the node polls it, else
    // Claude Code's own cached value, which only /usage refreshes.
    Series("claude, 5 hours", "%", 100.0) { it["usage.five_hour_pct"] },
    Series("claude, 7 days", "%", 100.0) { it["usage.seven_day_pct"] },
    Series("claude, 7 days, Fable", "%", 100.0) { it["usage.seven_day_fable_pct"] },
)

/** What a chart's name leaves out: how much of how much, how a battery stands, how old a limit is. */
private fun detailOf(s: Series, latest: Map<String, Double>): String? {
    return when {
        s.name == "memory" -> {
            val used = latest["mem.used_bytes"]; val total = latest["mem.total_bytes"]
            if (used != null && total != null) "${gigabytes(used)} of ${gigabytes(total)}" else null
        }
        s.name == "battery" -> latest["battery.charge_pct"]?.let {
            when {
                latest["battery.charging"] == 1.0 -> "charging"
                latest["battery.on_power"] == 1.0 -> "on power"
                latest["battery.on_power"] == 0.0 -> "on battery"
                else -> null
            }
        }
        s.name == "battery health" -> listOfNotNull(
            "full charge against new",
            latest["battery.cycles"]?.let { "%.0f cycles".format(it) },
            latest["battery.temp_c"]?.let { "%.0f °C".format(it) },
        ).joinToString(", ")
        s.name.startsWith("claude") -> when (val age = latest["usage.age_s"]) {
            null -> null
            0.0 -> "live from the usage endpoint"
            else -> "from /usage, ${ago(System.currentTimeMillis() - (age * 1000).toLong(), System.currentTimeMillis())}"
        }
        else -> null
    }
}

/** One machine (docs/design, *About a session, a machine*): itself, its load over a chosen span,
 *  refreshed every minute, its sessions, its shells, and what it runs with. */
@Composable
fun HealthScreen(
    model: MachinesModel,
    snackbar: SnackbarHostState,
    nodeId: String,
    back: () -> Unit,
    openSession: (SessionInfo) -> Unit,
    openShell: (Shell) -> Unit,
) {
    val conn = model.conn
    val p = paint
    val node = conn.node(nodeId)
    val up = node?.connected == true
    var range by remember { mutableIntStateOf(0) }
    var all by remember { mutableStateOf(false) }
    // The time and the peak under each chart, from a tap on one.
    var facts by remember { mutableStateOf(false) }
    var awake by remember { mutableStateOf(false) }
    var account by remember { mutableStateOf(false) }
    var ending by remember { mutableStateOf<ShellInfo?>(null) }
    // Each metric's latest value, not the latest sample's: the usage poller's samples carry
    // only the usage windows, and keep-awake's own only its two flags.
    val latest = buildMap { for (point in model.health) for (m in point.metrics) put(m.name, m.value) }
    // The keep-awake switch as the node last reported it, or as just set from here until
    // the node reports that (ADR-0034).
    val reported = latest["node.keep_awake_enabled"]?.let { it == 1.0 }
    var switched by remember(nodeId) { mutableStateOf<Boolean?>(null) }
    LaunchedEffect(reported) { if (reported == switched) switched = null }
    val keepAwake = switched ?: reported
    val scope = rememberCoroutineScope()
    fun load() = model.loadHealth(nodeId, System.currentTimeMillis() - ranges[range].second * 3_600_000)
    LaunchedEffect(nodeId, range) {
        while (true) {
            load()
            delay(60_000)
        }
    }
    LaunchedEffect(conn.link, up, model.shells.size) { model.loadHeld() }
    val points = model.health.map { q -> q.timeMs to q.metrics.associate { it.name to it.value } }
    val charts = series.mapNotNull { s ->
        val values = if (s.rate) {
            // Between samples that carry the metric: the usage poller's own samples
            // fall in between and carry only the usage windows.
            points.mapNotNull { (t, m) -> s.pick(m)?.let { t to it } }
                .zipWithNext { (t0, _), (t, v) -> t to v / ((t - t0) / 1000.0).coerceAtLeast(1.0) }
        } else points.mapNotNull { (t, m) -> s.pick(m)?.let { t to it } }
        if (values.isEmpty()) null else s to values
    }
    val sessions = conn.sessions.filter { it.nodeId == nodeId }
    val held = model.held[nodeId].orEmpty()
    Box(Modifier.fillMaxSize()) {
        // The head stays, so that its way back is in reach from the page's end.
        LazyColumn(Modifier.fillMaxSize().padding(top = 50.dp * grown), contentPadding = PaddingValues(top = 16.dp, bottom = 24.dp)) {
            item(key = "itself") { Itself(node, latest) }
            item(key = "load") {
                // Its hours reach into the first chart.
                Headline(Pane.Load, Modifier.zIndex(1f).padding(top = 36.dp), end = {
                    Row(horizontalArrangement = Arrangement.spacedBy(31.dp)) {
                        // 48 or more from the middle of one to the next one's.
                        ranges.forEachIndexed { i, (name, _) -> Quiet(name, "The last $name", Modifier.padding(vertical = 8.dp), on = i == range) { range = i } }
                    }
                })
                if (charts.isEmpty()) Lines { Line(Modifier.step(35.dp)) { Words(if (model.healthLoading) "one moment" else "No samples in this time. A node reports twice a minute while it runs.", color = p.textDim, lines = 3) } }
            }
            items(charts.filter { all || it.first.name in FIRST }, key = { it.first.name }) { (s, values) ->
                Measure(s, values, detailOf(s, latest), facts) { facts = !facts }
            }
            if (charts.any { it.first.name !in FIRST }) item(key = "all") {
                Lines(Modifier.press { all = !all }) {
                    Line(Modifier.step(39.dp), sign = { GlyphSign(if (all) "down" else "next", p.textDim) }) {
                        Words(if (all) "the first three" else charts.map { it.first.name }.filter { it !in FIRST }.let { "and ${it.size} more" }, color = p.textDim)
                    }
                }
            }
            if (sessions.isNotEmpty()) {
                item(key = "sessions") { Headline(Pane.Sessions, Modifier.padding(top = 47.dp, bottom = 10.dp), note = "${sessions.size}") }
                items(sessions.sortedByDescending { it.startedMs }, key = { "s" + it.id }) { s ->
                    val waits = conn.pending.any { it.nodeId == s.nodeId && it.sessionId == s.id }
                    Lines(Modifier.press("Open the session") { openSession(s) }, foot = 19.dp) {
                        Line(Modifier.step(29.dp), sign = { SignMark(if (waits) Sign.NeedsYou else if (sessionWorking(s)) Sign.Works else Sign.Ready) }, end = { Words(shortAge(s.startedMs), color = p.textDim) }) { Words(s.title(), Modifier.titleOf(pageOf(s.nodeId, s.id))) }
                    }
                }
            }
            if (up && (node.terminal || held.isNotEmpty())) {
                item(key = "shells") { Headline(Pane.Shells, Modifier.padding(top = 43.dp, bottom = 6.dp), note = "${held.size}") }
                items(held, key = { "h" + it.id }) { info ->
                    val here = model.shells.any { it.nodeId == nodeId && it.shellId == info.id && it.ended == null }
                    val note = listOfNotNull(
                        if (here) "open here" else info.clients.toInt().takeIf { it > 0 }?.let { "$it on it" },
                        shortAge(info.startedMs),
                    ).joinToString(", ")
                    ShellLine(info.title.ifEmpty { "shell ${info.id.take(6)}" }, note, "End this shell", { ending = info }) { openShell(model.attach(node, info)) }
                }
            }
            if (up) {
                item(key = "runs") {
                    Headline(Pane.RunsWith, Modifier.padding(top = 43.dp, bottom = 14.dp))
                    if (conn.claudeTokens.isNotEmpty()) Pick("account", "account", node.defaultClaudeToken.ifEmpty { "own login" }, seal = node.defaultClaudeToken.ifEmpty { null }, kind = SealKind.Account) { account = true }
                    if (keepAwake != null) Pick("awake", "awake", if (keepAwake) "kept awake" else "may sleep") { awake = true }
                }
            }
        }
        Lines(foot = 16.dp) {
            Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }, end = { Words(node?.version.orEmpty(), color = p.textDim) }) { Words("this machine", strong = true) }
        }
        Box(Modifier.size(width = 64.dp, height = 50.dp).press("Back", onClick = back).semantics { contentDescription = "Back" })
        Notices(snackbar, Modifier.align(Alignment.BottomCenter))
    }
    if (account && node != null) Sheet({ account = false }) {
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Lines(foot = 11.dp, hang = true) {
                Line(Modifier.step(34.dp)) { Words("account", strong = true) }
                Line(Modifier.step(20.dp)) { Words("What sessions started here run under when none is picked.", color = p.textDim, lines = 3) }
            }
            for ((name, label) in listOf("" to "${node.name}'s own login") + conn.claudeTokens.filter { runsUnder(it, "") }.map { it.name to it.name }) {
                OneOf(label, "", name == node.defaultClaudeToken) { account = false; conn.setDefaultClaudeToken(nodeId, name) }
            }
        }
    }
    if (awake) Sheet({ awake = false }) {
        fun set(on: Boolean) {
            awake = false
            switched = on
            model.setKeepAwake(nodeId, on)
            // The node reports a change within seconds; read it back.
            scope.launch {
                delay(5_000)
                load()
                // Then what the node says, even if it is not what was asked.
                delay(3_000)
                switched = null
            }
        }
        Spacer(Modifier.height(12.dp))
        OneOf("kept awake", "no idle sleep while a session works" + if (keepAwake == true && switched == null) (if (latest["node.keep_awake"] == 1.0) "; it holds the machine awake now" else "; nothing works now") else "", keepAwake == true) { set(true) }
        OneOf("may sleep", "as the machine's own settings say", keepAwake != true) { set(false) }
        Spacer(Modifier.height(16.dp))
    }
    ending?.let { info ->
        AsksFirst(
            "end this shell?",
            "${shownName(info.title).ifEmpty { "The shell" }} on ${node?.name.orEmpty()} is killed, with whatever runs in it, for everybody on it.",
            keep = "keep it", go = "end it", dismiss = { ending = null },
        ) {
            ending = null
            model.shells.filter { it.nodeId == nodeId && it.shellId == info.id }.forEach(model::closeShell)
            model.killShell(nodeId, info.id)
        }
    }
}

/** A machine opened as itself: its seal at 96, its name, whether it is up and how the hub reaches
 *  it, and what is wrong with it. */
@Composable
private fun Itself(node: NodeInfo?, latest: Map<String, Double>) = Row(Modifier.padding(start = Guide.Margin, end = Guide.Right)) {
    val p = paint
    val up = node?.connected == true
    Seal(node?.name.orEmpty(), 96.dp, off = !up)
    Lines(Modifier.padding(start = 15.dp).weight(1f)) {
        Words(androidx.compose.ui.text.AnnotatedString(node?.name ?: "a gone machine"), Modifier.step(24.dp), style = Type.Title)
        Words(
            when {
                node == null -> "the hub knows it no more"
                !up -> "off, seen ${shortAge(node.lastSeenMs)} ago"
                node.tailnet.isEmpty() -> "up, plain tcp"
                else -> "up, on ${node.tailnet}"
            },
            Modifier.step(28.dp), color = p.textSoft, lines = 2,
        )
        wrong(latest)?.let { Words(it, Modifier.step(24.dp), color = p.bad) }
    }
}

/** A measure: its name and number, and its line; with [facts] when it began and its peak under it. */
@Composable
private fun Measure(s: Series, values: List<Pair<Long, Double>>, detail: String?, facts: Boolean, tap: () -> Unit) {
    val p = paint
    val now = values.last().second
    // Pink says that something is wrong. A busy machine is not.
    val bad = if (s.name == "battery") now < 20 else (s.name == "disk" || s.name.startsWith("claude")) && now >= FULL
    Column(Modifier.press("Its peak and times", onClick = tap)) {
        Lines(foot = 12.dp) {
            Line(Modifier.step(35.dp), end = { Words(s.label(now), color = if (bad) p.bad else p.text, strong = true) }) {
                Words(listOfNotNull(s.name, detail).joinToString(", "), color = p.textDim)
            }
        }
        Chart(values, s.max ?: (values.maxOf { it.second }.coerceAtLeast(1e-9) * 1.1), Modifier.padding(start = Guide.Margin, end = Guide.Right).fillMaxWidth().height(36.dp), bad)
        if (facts) Lines(foot = 0.dp) {
            Line(Modifier.step(20.dp), end = { Words("peak ${s.label(values.maxOf { it.second })}", color = p.textDim) }) { Words("${clockTime(values.first().first)} to ${clockTime(values.last().first)}", color = p.textDim) }
        }
    }
}
