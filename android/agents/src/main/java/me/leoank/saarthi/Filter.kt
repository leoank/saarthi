package me.leoank.saarthi

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.countedBy
import uniffi.saarthi_core.filterCount
import uniffi.saarthi_core.filterLauncher
import uniffi.saarthi_core.filterMatches
import uniffi.saarthi_core.filterPhrases
import uniffi.saarthi_core.launcherLabel
import uniffi.saarthi_core.repoOf

/** This phone, as the filter's launcher; the hub's name for it comes with the first node list. */
const val FILTER_YOU = "you"

/** The core's filter (phase PHS-20261209-gmam6v item 6), as the screens ask it. */
fun SessionsFilter.count(withRepo: Boolean = true): Int = filterCount(this, withRepo).toInt()
fun SessionsFilter.matches(s: SessionInfo, you: String, withRepo: Boolean = true): Boolean = filterMatches(this, s, you, withRepo)

/** The filter's parts as short phrases: `ghost001`, `app`, `by you`, `job=1234`. */
internal fun filterSummary(model: AgentsModel, withRepo: Boolean): List<String> {
    val f = model.filter
    val node = f.nodeId.ifEmpty { null }?.let { model.conn.node(it)?.name } ?: "a gone machine"
    return filterPhrases(f, node, model.conn.you, withRepo)
}

/** Every part of the filter, each a list of choices with how many sessions it keeps: who launched them, the
 *  machine, the repository (the home screen's) and labels, written or picked from those the sessions carry.
 *  Each choice applies at once, so the list behind shows it. A number is what a choice would give in place of the one that is
 *  on, with the others kept: of the live sessions counted here, of the earlier ones by the hub, as it has them all. */
@Composable
fun FilterSheet(model: AgentsModel, withRepo: Boolean, dismiss: () -> Unit) = Sheet(dismiss) {
    val p = paint
    val conn = model.conn
    val f = model.filter
    val you = conn.you
    // What there is to choose from: the live sessions, and in history what it has loaded too.
    val known = (conn.sessions + if (withRepo) emptyList() else model.history.map { it.session }).distinctBy { it.nodeId to it.id }
    fun set(g: SessionsFilter) = model.changeFilter(g)
    if (!withRepo) LaunchedEffect(f, conn.link) { model.count() }
    val c = model.counts
    fun live(g: SessionsFilter): Int = known.count { g.matches(it, you, withRepo) }
    /** With a filter in which only the launcher is another. What no launcher is known of is in none of the hub's. */
    fun by(g: SessionsFilter): Int? = if (withRepo) live(g) else if (g.launcher.isEmpty()) c?.total?.toInt()?.takeIf { f.launcher.isEmpty() } else c?.let { countedBy(it.launchers, filterLauncher(g, you)).toInt() }
    fun on(g: SessionsFilter): Int? = if (withRepo) live(g) else if (g.nodeId.isEmpty()) c?.nodes?.sumOf { it.sessions.toInt() } else c?.let { it.nodes.firstOrNull { n -> n.value == g.nodeId }?.sessions?.toInt() ?: 0 }
    var allRepos by rememberSaveable { mutableStateOf(false) }
    var label by remember { mutableStateOf(TextFieldValue("")) }

    @Composable
    fun choice(name: String, on: Boolean, to: SessionsFilter, n: Int?, note: String = "", seal: Pair<String, SealKind>? = null, off: Boolean = false) = OneOf(name, note, on, there = n != 0, end = {
        Row {
            if (seal != null) Seal(seal.first, 18.dp, Modifier.padding(end = 12.dp).beside().alignByBaseline(), off = off, kind = seal.second)
            if (n != null) Words("$n", Modifier.alignByBaseline(), color = p.textDim)
        }
    }) { set(to) }

    Column(Modifier.imePadding()) {
        Lines(foot = 11.dp) {
            Line(Modifier.step(34.dp), end = { Words(if (withRepo) "${live(f)} of ${known.size}" else c?.total?.toString().orEmpty(), color = p.textDim) }) { Words("which sessions", strong = true) }
            // Which hub this list is of and how the phone reaches it (ADR-0076).
            if (withRepo) Line(Modifier.step(20.dp)) { Words(listOfNotNull("on ${conn.hubName}", conn.tailnet?.let(::netLabel)).joinToString(", "), color = p.textDim) }
        }
        Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
            Part("launched by")
            choice("anyone", f.launcher.isEmpty(), f.copy(launcher = ""), by(f.copy(launcher = "")))
            choice("this phone", f.launcher == FILTER_YOU, f.copy(launcher = FILTER_YOU), by(f.copy(launcher = FILTER_YOU)), seal = you.removePrefix("client:").ifEmpty { null }?.let { it to SealKind.Client })
            choice("by hand at a machine", f.launcher == "node:", f.copy(launcher = "node:"), by(f.copy(launcher = "node:")), "In a terminal, or under saarthi run.")
            choice("any client or app", f.launcher == "client:", f.copy(launcher = "client:"), by(f.copy(launcher = "client:")), "Started through the hub.")
            choice("another session", f.launcher == "session:", f.copy(launcher = "session:"), by(f.copy(launcher = "session:")), "What an agent started by itself.")
            for (l in (known.map { it.launchedBy } + if (withRepo) emptyList() else c?.launchers.orEmpty().map { it.value }).filter { it.isNotEmpty() && it != you && !it.startsWith("node:") && !it.startsWith("session:") }.distinct().sorted()) {
                choice(launcherLabel(l, you), f.launcher == l, f.copy(launcher = l), by(f.copy(launcher = l)), seal = l.takeIf { it.startsWith("client:") }?.let { it.removePrefix("client:") to SealKind.Client })
            }
            if (conn.nodes.size > 1 || f.nodeId.isNotEmpty()) {
                Part("machine")
                choice("any machine", f.nodeId.isEmpty(), f.copy(nodeId = ""), on(f.copy(nodeId = "")))
                val (apps, machines) = conn.nodes.sortedBy { it.name }.partition { it.app.isNotEmpty() }
                for (n in machines) choice(n.name, f.nodeId == n.id, f.copy(nodeId = n.id), on(f.copy(nodeId = n.id)), "", n.name to SealKind.Machine, off = !n.connected)
                // A node that lives in an app is no machine (phase PHS-20261126-f3e51h item 16).
                if (apps.isNotEmpty()) Part("app")
                for (n in apps) choice(n.appName, f.nodeId == n.id, f.copy(nodeId = n.id), on(f.copy(nodeId = n.id)), n.name, n.name to SealKind.Machine, off = !n.connected)
            }
            val repos = if (!withRepo) emptyList() else known.map { repoOf(it) }.filter { it.isNotBlank() }.groupingBy { it }.eachCount().entries.sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key }).map { it.key }
            if (repos.size > 1 || withRepo && f.repo.isNotEmpty()) {
                Part("repository", "${repos.size}")
                choice("any repository", f.repo.isEmpty(), f.copy(repo = ""), live(f.copy(repo = "")))
                // The busiest first; a long list folds after a few, the chosen one always shown.
                val shown = if (allRepos || repos.size <= REPOS_FOLDED + 1) repos else (repos.take(REPOS_FOLDED) + listOf(f.repo).filter { it.isNotEmpty() }).distinct()
                for (r in shown) choice(r, f.repo == r, f.copy(repo = r), live(f.copy(repo = r)))
                if (shown.size < repos.size) Act("all ${repos.size}", icon = "down") { allRepos = true }
            }
            Part("labels")
            for ((k, v) in f.labels.toSortedMap()) Lines(foot = 13.dp, hang = true) {
                ButtonLine(Modifier.step(23.dp), sign = { SignMark(Sign.Here) }, buttons = { GlyphButton("close", "Take $k off", p.textDim) { set(f.copy(labels = f.labels - k)) } }) { Words("$k=$v", strong = true) }
            }
            // Those the sessions carry, with how many carry each, to pick rather than write.
            val carried = (known.flatMap { it.labels.entries.map { e -> e.key to e.value } } + if (withRepo) emptyList() else c?.labels.orEmpty().flatMap { l -> l.values.map { l.key to it.value } })
                .distinct().filter { (k, v) -> f.labels[k] != v }
                .map { kv -> kv to if (withRepo) live(f.copy(labels = f.labels + kv)) else c?.labels?.firstOrNull { it.key == kv.first }?.let { l -> l.values.firstOrNull { it.value == kv.second }?.sessions?.toInt() ?: 0 } }
                .sortedWith(compareByDescending<Pair<Pair<String, String>, Int?>> { it.second ?: 0 }.thenBy { it.first.first }).take(12)
            for ((kv, n) in carried) OneOf("${kv.first}=${kv.second}", "", false, there = n != 0, end = { if (n != null) Words("$n", color = p.textDim) }) { set(f.copy(labels = f.labels + kv)) }
            val key = label.text.substringBefore('=').trim()
            // As the hub checks them.
            val good = '=' in label.text && key.length in 1..64 && key.all { it.isLetterOrDigit() && it.code < 128 || it in "_.-/" }
            Lines(foot = 23.dp, hang = true) {
                Line(Modifier.step(33.dp), sign = { GlyphSign("plus", p.text) }, end = if (!good) null else ({ Quiet("add it", on = true) { set(f.copy(labels = f.labels + (key to label.text.substringAfter('=').trim().take(256)))); label = TextFieldValue("") } })) {
                    Writing(label, { label = it.copy(text = it.text.replace("\n", "")) }, "key=value", waits = false)
                }
            }
        }
        if (f.count(withRepo) > 0) Acts(Modifier.padding(bottom = 8.dp)) { Ask("show every session") { set(SessionsFilter()) } }
    }
}

/** Repositories listed before the rest fold. */
private const val REPOS_FOLDED = 6
