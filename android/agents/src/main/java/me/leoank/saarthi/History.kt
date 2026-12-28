package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.delay
import uniffi.saarthi_core.SearchHit
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.dayLabel
import uniffi.saarthi_core.dollars
import uniffi.saarthi_core.historyDays
import uniffi.saarthi_core.lasted
import uniffi.saarthi_core.sessionWorking

/** Past and live sessions by the project they belong to (docs/design, *History*), under the filter
 *  Home shares. A project's sessions come from the hub as it is
 *  opened, newest first; those that belong to none stand first and can be given one, several at a
 *  time. A row opens the session; an ended one can be resumed there (ADR-0036), and is deleted
 *  with a long press. [here] is the session that stands beside the list, unfolded. */
@Composable
fun HistoryScreen(model: AgentsModel, snackbar: SnackbarHostState, back: () -> Unit, here: SessionInfo? = null, openSession: (SessionInfo) -> Unit) {
    val conn = model.conn
    val projects = model.projects
    val p = paint
    // The hub filters by launcher and labels; `you` comes with the first node list.
    val hubSide = Triple(model.filter.nodeId, model.launchedBy(), model.filter.labels)
    var deleting by remember { mutableStateOf<SessionInfo?>(null) }
    var filtering by remember { mutableStateOf(false) }
    // What was opened, by the project's name, empty for those without one.
    val open = projects.open
    // Sessions being chosen for a project, and whether it is asked for.
    val chosen = remember { mutableStateListOf<Pair<String, String>>() }
    var choosing by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    // What a filter leaves out is neither open nor chosen.
    LaunchedEffect(hubSide) { if (projects.filter != hubSide) { projects.filter = hubSide; open.clear(); chosen.clear(); choosing = false } }
    LaunchedEffect(conn.link) { if (conn.link == Link.Connected) projects.load() }
    // What a filter has, and what another choice in it would have, is the hub's to say.
    LaunchedEffect(hubSide, conn.link, conn.sessions.size, projects.known) { if (conn.link == Link.Connected) model.count() }
    val counted = model.counts?.labels?.firstOrNull { it.key == PROJECT }
    val filtered = model.filter.count(withRepo = false) > 0
    /** How many sessions a project, or none (empty), has with the filter; null where the hub does not count. */
    fun many(name: String): Int? = when {
        counted != null -> if (name.isEmpty()) counted.without.toInt() else counted.values.firstOrNull { it.value == name }?.sessions?.toInt() ?: 0
        filtered -> null
        else -> if (name.isEmpty()) projects.without else projects.known[name]
    }
    fun toggle(name: String) { if (open.remove(name) == null) open[name] = ProjectPast(model, name.removePrefix(OF_APP), app = name.startsWith(OF_APP)).also { it.load() } else if (name.isEmpty()) { choosing = false; chosen.clear() } }
    // What an app began stands under its name, after the person's.
    val apps = conn.nodes.map { it.appName }.filter { it.isNotEmpty() }.distinct().sorted()
    val live = conn.sessions.groupingBy { s -> conn.appOf(s).let { if (it.isEmpty()) projects.of(s) else OF_APP + it } }.eachCount()
    // Those one works on now first, then the largest.
    val names = projects.names().sortedByDescending { many(it) ?: projects.known[it] ?: 0 }.sortedByDescending { many(it) != 0 && live[it] ?: 0 > 0 }

    @Composable
    fun Past(s: SessionInfo, title: String, cost: Double, continued: Boolean) {
        val key = s.nodeId to s.id
        val picks = choosing && projects.of(s).isEmpty()
        PastRow(
            s, title, conn.whoBegan(s), conn.node(s.nodeId)?.name ?: "a gone machine", cost, continued,
            sign = when {
                picks && key in chosen || here?.id == s.id -> Sign.Here
                picks -> null
                s.endedMs != null -> null
                else -> if (sessionWorking(s)) Sign.Works else Sign.Ready
            },
            hold = if (s.endedMs != null) ({ deleting = s }) else null,
        ) { if (!picks) openSession(s) else if (!chosen.remove(key)) chosen.add(key) }
    }

    fun LazyListScope.project(name: String, title: String, count: Int?) {
        val past = open[name]
        item(key = "p$name") {
            Lines(Modifier.press(if (past != null) "Fold it" else "Show its sessions") { toggle(name) }, foot = 19.dp) {
                Line(
                    Modifier.step(29.dp), sign = { GlyphSign(if (past != null) "down" else "next", p.textDim) },
                    end = { Words(listOfNotNull(live[name]?.takeIf { !filtered }?.let { "$it live" }, count?.let { "$it" }).joinToString(", "), color = p.textDim) },
                ) { Words(title, strong = name.isNotEmpty() && !name.startsWith(OF_APP), color = if (name.isEmpty()) p.attention else if (name.startsWith(OF_APP)) p.textSoft else p.text) }
            }
        }
        if (past == null) return
        val items = past.items
        if (name.isEmpty() && items.isNotEmpty()) item(key = "give") {
            if (!choosing) Acts(Modifier.padding(bottom = 8.dp)) { Ask("give them a project") { choosing = true } }
            else Lines(foot = 9.dp, hang = true) { Line(Modifier.step(20.dp), end = { Quiet("stop") { choosing = false; chosen.clear() } }) { Words("which belong together?", color = p.textSoft) } }
        }
        for (d in historyDays(items, System.currentTimeMillis(), offsetSeconds())) {
            item(key = "d$name${d.date}") { Lines(foot = 9.dp, hang = true) { Line(Modifier.step(24.dp)) { Words(d.label.lowercase(), color = p.textDim) } } }
            for (g in d.groups) for ((i, h) in (listOf(g.item) + g.continued).withIndex()) item(key = "h" + h.session.nodeId + h.session.id) {
                // A name or Claude Code's title, else the first prompt, else the folder.
                Past(h.session, h.session.title.ifBlank { h.title.ifEmpty { if (i > 0) "continued" else h.session.name() } }, h.costUsd, continued = i > 0)
            }
        }
        item(key = "more$name") {
            val said = when {
                past.loading -> "one moment"
                past.error != null -> past.error!!
                name.isEmpty() && items.isEmpty() -> "every session has a project"
                items.isEmpty() -> if (name.startsWith(OF_APP)) "none yet" else "none passes the filter"
                else -> null
            }
            Lines(foot = 13.dp, hang = true) { if (said != null) Line(Modifier.step(20.dp)) { Words(said, color = if (past.error != null) p.bad else p.textDim, lines = 3) } }
            if (past.more && !past.loading && past.seen > 0) Act("older", icon = "down") { past.load(older = true) }
        }
    }

    Column(Modifier.fillMaxSize()) {
        PageHead("history", Pane.History, back)
        Box {
            Lines(Modifier.press("Choose what is shown") { filtering = true }, foot = 19.dp) {
                Line(Modifier.step(29.dp), sign = { GlyphSign("sift", p.textDim) }, end = if (filtered) null else ({ Glyph("down", p.textDim, Modifier.padding(end = Guide.Bearing).beside()) })) {
                    Words(if (filtered) filterSummary(model, withRepo = false).joinToString(", ") else "all sessions", color = if (filtered) p.text else p.textSoft)
                }
            }
            if (filtered) GlyphButton("close", "Show every session", p.textSoft, modifier = Modifier.align(Alignment.TopEnd).padding(top = 14.dp).lineHigh()) { model.changeFilter(SessionsFilter()) }
        }
        Box(Modifier.weight(1f)) {
            LazyColumn(state = projects.list, contentPadding = PaddingValues(bottom = 24.dp), modifier = Modifier.fillMaxSize()) {
                if (many("") != 0) project("", "without a project", many(""))
                for (n in names) if (many(n) != 0) project(n, n, many(n))
                // They lead nowhere, and are said.
                val none = names.filter { many(it) == 0 }
                if (none.isNotEmpty()) item(key = "nowhere") { Lines(foot = 13.dp, hang = true) { Line(Modifier.step(29.dp)) { Words("none in ${none.joinToString(", ")}", color = p.textDim, lines = 3) } } }
                if (apps.isNotEmpty()) item(key = "apps") { Hairline(Modifier.padding(top = 8.dp, bottom = 5.dp)) }
                for (a in apps) project(OF_APP + a, "begun by $a", null)
                if (names.isEmpty()) item(key = "none") {
                    Lines { Line(Modifier.step(31.dp)) { Words(if (conn.link == Link.Connected) "No project yet. Give your sessions one, and they stand here by it." else "What there is, ${conn.hubName} knows.", color = p.textDim, lines = 3) } }
                }
            }
            Notices(snackbar, Modifier.align(Alignment.BottomCenter))
        }
        if (choosing) Ends("give ${if (chosen.isEmpty()) "them" else "${chosen.size}"} a project", enabled = chosen.isNotEmpty(), felt = false) { asking = true }
    }
    if (filtering) FilterSheet(model, withRepo = false) { filtering = false }
    if (asking) {
        val rows = open[""]?.items.orEmpty().map { it.session }.filter { (it.nodeId to it.id) in chosen }
        // Those of the folder most of them ran in.
        val choices = rows.groupBy { it.nodeId to it.cwd }.maxByOrNull { it.value.size }?.value?.first()?.let { projects.choices(it.nodeId, it.cwd, it.gitBranch) }.orEmpty()
        ProjectSheet(projects, "", choices, "What ${if (chosen.size == 1) "this session belongs" else "these ${chosen.size} sessions belong"} to.", dismiss = { asking = false }) { name ->
            // An opened project is loaded again, with what it was given; what it could not be given stays chosen.
            projects.give(chosen.toList(), name) { failed ->
                open[name]?.load()
                chosen.clear()
                chosen.addAll(failed)
                choosing = failed.isNotEmpty()
            }
        }
    }
    deleting?.let { s ->
        DeleteDialog(s.title(), dismiss = { deleting = null }) {
            deleting = null
            model.deleteSession(s) { open.values.forEach { it.drop(s) } }
        }
    }
}

/** Before an app's name where projects are by name: no project's begins with it. */
private const val OF_APP = "\u0000"

/** A session of the past: its title and how long it ran, and where; a live one has its sign. */
@Composable
private fun PastRow(s: SessionInfo, title: String, by: String, machine: String, cost: Double, continued: Boolean, sign: Sign?, hold: (() -> Unit)?, open: () -> Unit) {
    val p = paint
    val ran = s.endedMs?.let { lasted(it - s.startedMs) } ?: "live"
    if (continued) {
        Lines(Modifier.press("Open it", onHold = hold, onClick = open), foot = 9.dp) {
            Line(Modifier.step(21.dp), sign = { if (sign == Sign.Here) SignMark(sign) else GlyphSign("fork", p.textDim) }, end = { Words(ran, color = p.textDim) }) { Words(title, color = p.textSoft) }
        }
        return
    }
    Lines(Modifier.press("Open it", onHold = hold, onClick = open), foot = 11.dp, hang = true) {
        Line(Modifier.step(21.dp), sign = sign?.let { { SignMark(it) } }, end = { Words(ran, color = p.textDim) }) { Words(title, Modifier.titleOf(pageOf(s.nodeId, s.id)), strong = true, lines = if (LocalNarrow.current) 2 else 1) }
        if (by.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(by, color = p.textDim) }
        Line(Modifier.step(24.dp), end = if (cost > 0.0) ({ Words(dollars(cost), color = p.textDim) }) else null) { Place(machine, s.where()) }
    }
}

/** The search of every session (ADR-0063), in the sheet that rises from the area over the tabs: a line to
 *  write on and under it what it finds, a moment after typing stops, under the filter. What was asked
 *  stays while the app runs. */
@Composable
fun search(model: AgentsModel, openSession: (SessionInfo, String) -> Unit): Deed {
    val conn = model.conn
    var field by remember { mutableStateOf(TextFieldValue("")) }
    val query = field.text.trim()
    LaunchedEffect(query, model.filter.nodeId, model.launchedBy(), model.filter.labels) {
        delay(250)
        model.search(query, model.filter.nodeId)
    }
    return Deed("search", Pane.Search, "Search every session", deep = 1, note = { if (query.isNotEmpty() && !LocalNarrow.current) Words(query, Modifier.widthIn(max = 96.dp), color = paint.textDim) }) { r ->
        val p = paint
        Lines(foot = 13.dp) {
            Line(Modifier.step(29.dp), sign = { GlyphSign("find", p.text) }, end = if (field.text.isEmpty()) null else ({
                GlyphButton("close", "Clear the search", p.textSoft, after = Guide.Bearing, modifier = Modifier.beside()) { field = TextFieldValue("") }
            })) { Writing(field, { field = it.copy(text = it.text.replace("\n", "")) }, "what was said?", Modifier.focusRequester(r.focus), lines = 1) }
        }
        Hairline()
        LazyColumn(contentPadding = PaddingValues(bottom = 16.dp), modifier = Modifier.fillMaxWidth().fillMaxHeight()) {
            val filtered = model.filter.count(withRepo = false) > 0
            if (filtered) item(key = "of") {
                Lines(foot = 0.dp, hang = true) { Line(Modifier.step(28.dp), end = { Quiet("in all") { model.changeFilter(SessionsFilter()) } }) { Words("only of " + filterSummary(model, withRepo = false).joinToString(", "), color = p.textSoft) } }
            }
            item(key = "found") {
                val n = model.searchHits.size
                Lines(foot = 9.dp, hang = true) {
                    Line(Modifier.step(28.dp)) {
                        Words(when {
                            query.isEmpty() -> "What you typed, what Claude said, titles and folders. Every word has to be there."
                            model.searching || model.searched != query -> "searching"
                            n == 0 -> "nobody said it"
                            n == 1 -> "1 session says it"
                            else -> "$n sessions say it"
                        }, color = p.textDim, lines = 3)
                    }
                }
            }
            if (query.isNotEmpty()) items(model.searchHits, key = { "s" + it.session.nodeId + it.session.id }) { hit ->
                CompositionLocalProvider(LocalFind provides query) { FoundRow(hit, conn.whoBegan(hit.session), conn.node(hit.session.nodeId)?.name ?: "a gone machine") { r.close(); openSession(hit.session, query) } }
            }
        }
    }
}

/** A session a search found: its title, what was said around the words, and where. */
@Composable
private fun FoundRow(hit: SearchHit, by: String, machine: String, open: () -> Unit) {
    val s = hit.session
    val p = paint
    Lines(Modifier.press("Open it there", onClick = open), foot = 11.dp, hang = true) {
        Line(Modifier.step(21.dp)) { Words(s.title(), strong = true, lines = 2) }
        if (hit.snippet.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(found(hit.snippet), color = p.textSoft, lines = 3) }
        if (by.isNotEmpty()) Line(Modifier.step(20.dp)) { Words(by, color = p.textDim) }
        Line(Modifier.step(24.dp)) { Place(machine, "${s.where()}, ${dayLabel(s.startedMs, System.currentTimeMillis(), offsetSeconds()).lowercase()}") }
    }
}

@Composable
private fun Place(machine: String, place: String) = Row {
    Seal(machine, 18.dp, Modifier.padding(start = Guide.Bearing).beside().alignByBaseline())
    Words(machine, Modifier.padding(start = 7.dp).alignByBaseline(), color = paint.textSoft)
    Words(place, Modifier.padding(start = 17.dp).alignByBaseline(), color = paint.textDim)
}

/** How far east of UTC the phone's clock is now, for the core's days. */
internal fun offsetSeconds(): Int = ZoneId.systemDefault().rules.getOffset(Instant.now()).totalSeconds
