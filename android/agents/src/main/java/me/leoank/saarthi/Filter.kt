package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.filterCount
import uniffi.saarthi_core.filterMatches
import uniffi.saarthi_core.filterPhrases
import uniffi.saarthi_core.launcherLabel
import uniffi.saarthi_core.repoOf

/** This phone, as the filter's launcher; the hub's name for it comes with the first node list. */
const val FILTER_YOU = "you"

/** The core's filter (phase PHS-20261209-gmam6v item 6), as the screens ask it. */
fun SessionsFilter.count(): Int = filterCount(this, true).toInt()
fun SessionsFilter.matches(s: SessionInfo, you: String): Boolean = filterMatches(this, s, you, true)

/** The filter's parts as short phrases: `ghost001`, `app`, `by you`, `job=1234`. */
internal fun filterSummary(model: AgentsModel): List<String> {
    val f = model.filter
    val node = f.nodeId.ifEmpty { null }?.let { model.conn.node(it)?.name } ?: "a gone machine"
    return filterPhrases(f, node, model.conn.you, true)
}

/** Every part of the filter, each a list of choices with how many sessions it keeps: who launched them, the
 *  machine, the repository and labels, written or picked from those the sessions carry.
 *  Each choice applies at once, so the list behind shows it. A number is what a choice would give in place of the one that is
 *  on, with the others kept. The earlier sessions have filters of their own. */
@Composable
fun FilterSheet(model: AgentsModel, up: () -> Boolean, dismiss: () -> Unit) = Sheet(dismiss, up) {
    val p = paint
    val conn = model.conn
    val f = model.filter
    val you = conn.you
    val known by asSeen { conn.sessions.toList() }
    fun set(g: SessionsFilter) = model.changeFilter(g)
    /** How many a filter keeps, null until that is counted: the core is given every session for it, which took the thread that draws 66 ms. */
    @Composable
    fun live(g: SessionsFilter) = off<Int?>(null, known, g, you) { known.count { g.matches(it, you) } }
    var allRepos by rememberSaveable { mutableStateOf(false) }
    var label by remember { mutableStateOf(TextFieldValue("")) }

    @Composable
    fun choice(name: String, on: Boolean, to: SessionsFilter, note: String = "", seal: Pair<String, SealKind>? = null, off: Boolean = false) = Piece {
        val n = live(to)
        OneOf(name, note, on, there = n != 0, end = { Row {
            if (seal != null) Seal(seal.first, 18.dp, Modifier.padding(end = 12.dp).beside().alignByBaseline(), off = off, kind = seal.second)
            Words(n?.toString().orEmpty(), Modifier.alignByBaseline(), color = p.textDim)
        } }) { set(to) }
    }

    Column(Modifier.imePadding()) {
        Lines(foot = 11.dp) {
            Line(Modifier.step(34.dp), end = { Words(live(f)?.let { "$it of ${known.size}" }.orEmpty(), color = p.textDim) }) { Words("which sessions", strong = true) }
            // Which hub this list is of and how the phone reaches it (ADR-0076).
            Line(Modifier.step(20.dp)) { Words(listOfNotNull("on ${conn.hubName}", conn.tailnet?.let(::netLabel)).joinToString(", "), color = p.textDim) }
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            Part("launched by")
            choice("anyone", f.launcher.isEmpty(), f.copy(launcher = ""))
            choice("this phone", f.launcher == FILTER_YOU, f.copy(launcher = FILTER_YOU), seal = you.removePrefix("client:").ifEmpty { null }?.let { it to SealKind.Client })
            choice("by hand at a machine", f.launcher == "node:", f.copy(launcher = "node:"), "In a terminal, or under saarthi run.")
            choice("any client or app", f.launcher == "client:", f.copy(launcher = "client:"), "Started through the hub.")
            choice("another session", f.launcher == "session:", f.copy(launcher = "session:"), "What an agent started by itself.")
            for (l in known.map { it.launchedBy }.filter { it.isNotEmpty() && it != you && !it.startsWith("node:") && !it.startsWith("session:") }.distinct().sorted()) {
                choice(launcherLabel(l, you), f.launcher == l, f.copy(launcher = l), seal = l.takeIf { it.startsWith("client:") }?.let { it.removePrefix("client:") to SealKind.Client })
            }
            if (conn.nodes.size > 1 || f.nodeId.isNotEmpty()) {
                Part("machine")
                choice("any machine", f.nodeId.isEmpty(), f.copy(nodeId = ""))
                val (apps, machines) = conn.nodes.sortedBy { it.name }.partition { it.app.isNotEmpty() }
                for (n in machines) choice(n.name, f.nodeId == n.id, f.copy(nodeId = n.id), "", n.name to SealKind.Machine, off = !n.connected)
                // A node that lives in an app is no machine (phase PHS-20261126-f3e51h item 16).
                if (apps.isNotEmpty()) Part("app")
                for (n in apps) choice(n.appName, f.nodeId == n.id, f.copy(nodeId = n.id), n.name, n.name to SealKind.Machine, off = !n.connected)
            }
            val repos = off(emptyList(), known) { known.map { repoOf(it) }.filter { it.isNotBlank() }.groupingBy { it }.eachCount().entries.sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key }).map { it.key } }
            if (repos.size > 1 || f.repo.isNotEmpty()) {
                Part("repository", "${repos.size}")
                choice("any repository", f.repo.isEmpty(), f.copy(repo = ""))
                // The busiest first; a long list folds after a few, the chosen one always shown.
                val shown = if (allRepos || repos.size <= REPOS_FOLDED + 1) repos else (repos.take(REPOS_FOLDED) + listOf(f.repo).filter { it.isNotEmpty() }).distinct()
                for (r in shown) choice(r, f.repo == r, f.copy(repo = r))
                if (shown.size < repos.size) Act("all ${repos.size}", icon = "down") { allRepos = true }
            }
            Part("labels")
            for ((k, v) in f.labels.toSortedMap()) Lines(foot = 13.dp, hang = true) {
                ButtonLine(Modifier.step(23.dp), sign = { SignMark(Sign.Here) }, buttons = { GlyphButton("close", "Take $k off", p.textDim) { set(f.copy(labels = f.labels - k)) } }) { Words("$k=$v", strong = true) }
            }
            // Those the sessions carry, with how many carry each, to pick rather than write.
            val carried = off(emptyList(), known, f, you) { known.flatMap { it.labels.entries.map { e -> e.key to e.value } }
                .distinct().filter { (k, v) -> f.labels[k] != v }
                .map { kv -> kv to f.copy(labels = f.labels + kv).let { g -> known.count { g.matches(it, you) } } }
                .sortedWith(compareByDescending<Pair<Pair<String, String>, Int>> { it.second }.thenBy { it.first.first }).take(12) }
            for ((kv, n) in carried) Piece { OneOf("${kv.first}=${kv.second}", "", false, there = n != 0, end = { Words("$n", color = p.textDim) }) { set(f.copy(labels = f.labels + kv)) } }
            val key = label.text.substringBefore('=').trim()
            // As the hub checks them.
            val good = '=' in label.text && key.length in 1..64 && key.all { it.isLetterOrDigit() && it.code < 128 || it in "_.-/" }
            Lines(foot = 23.dp, hang = true) {
                Line(Modifier.step(33.dp), sign = { GlyphSign("plus", p.text) }, end = if (!good) null else ({ Quiet("add it", on = true) { set(f.copy(labels = f.labels + (key to label.text.substringAfter('=').trim().take(256)))); label = TextFieldValue("") } })) {
                    Writing(label, { label = it.copy(text = it.text.replace("\n", "")) }, "key=value", waits = false)
                }
            }
        }
        if (f.count() > 0) Acts(Modifier.padding(bottom = 8.dp)) { Ask("show every session") { set(SessionsFilter()) } }
    }
}

/** What takes long to work out, off the thread that draws: what it was before, or [first], until it is known. */
@Composable
private fun <T> off(first: T, vararg of: Any?, what: () -> T): T {
    val now = remember { mutableStateOf(first) }
    LaunchedEffect(*of) { now.value = withContext(Dispatchers.Default) { what() } }
    return now.value
}

/** Repositories listed before the rest fold. */
private const val REPOS_FOLDED = 6
