package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.saarthi_core.HistoryItem
import uniffi.saarthi_core.SearchHit
import uniffi.saarthi_core.SessionCounts
import uniffi.saarthi_core.SessionFilter
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.countedBy
import uniffi.saarthi_core.dayLabel
import uniffi.saarthi_core.dollars
import uniffi.saarthi_core.filterLauncher
import uniffi.saarthi_core.historyDays
import uniffi.saarthi_core.historyPage
import uniffi.saarthi_core.lasted
import uniffi.saarthi_core.launcherLabel
import uniffi.saarthi_core.sessionWorking
import uniffi.saarthi_core.shownName

/** What the page of earlier sessions is asked for, kept while the app runs, so that back from a session it is as it was: words, and
 *  the filters, which are its own and not Home's. With words it has what was said, the best first, else the newest first. */
class Earlier(private val model: AgentsModel) {
    private val conn = model.conn
    var words by mutableStateOf(TextFieldValue(""))
    var nodeId by mutableStateOf("")
    /** Who began them, as the filter has it: [FILTER_YOU], a kind (`node:`), or one. */
    var launcher by mutableStateOf("")
    /** Null for any, empty for those without one. */
    var project by mutableStateOf<String?>(null)
    /** Those that run, or those that ended. */
    var live by mutableStateOf<Boolean?>(null)
    var person by mutableStateOf("")
    var labels by mutableStateOf(emptyMap<String, String>())

    val list = LazyListState()
    val items = mutableStateListOf<HistoryItem>()
    val hits = mutableStateListOf<SearchHit>()
    /** The words that [hits] are for. */
    var searched by mutableStateOf("")
        private set
    var loading by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    private var next by mutableStateOf("")
    val more: Boolean get() = next.isNotEmpty()
    /** What there is with these filters and words, and what each other choice would give; null where the hub does not count. */
    var counts by mutableStateOf<SessionCounts?>(null)
        private set
    /** How many there are at all; null where nobody says. */
    var all by mutableStateOf<Int?>(null)
        private set

    val query: String get() = words.text.trim()
    /** What a load depends on. */
    val asked: List<Any?> get() = listOf(query, nodeId, filterLauncher(SessionsFilter(launcher = launcher), conn.you), project, live, person, labels)

    private fun filter() = SessionFilter(
        launchedBy = filterLauncher(SessionsFilter(launcher = launcher), conn.you),
        labels = labels + (project?.takeIf { it.isNotEmpty() }?.let { mapOf(PROJECT to it) } ?: emptyMap()),
        without = if (project == "") listOf(PROJECT) else emptyList(),
        person = person,
        live = live,
    )

    /** Asks for them, and for the numbers, which are of the same moment. */
    suspend fun load() {
        val h = conn.connection ?: return
        val (q, f) = query to filter()
        loading = true
        try {
            coroutineScope {
                val counted = async { runCatching { h.countSessions(nodeId, q, null, f, keys()) }.getOrNull() }
                if (q.isEmpty()) {
                    val page = h.history(nodeId, "", historyPage(), f)
                    items.replaceAll(page.items)
                    next = page.next
                    model.projects.saw(page.items.map { it.session })
                } else {
                    hits.replaceAll(h.search(q, nodeId, f))
                }
                searched = q
                counts = counted.await()
            }
            error = null
            if (q.isEmpty() && f == SessionFilter("", emptyMap()) && nodeId.isEmpty()) all = counts?.total?.toInt()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            error = conn.describe(e)
        } finally {
            loading = false
        }
    }

    fun older() = conn.withHub { h ->
        if (loading || !more) return@withHub
        loading = true
        try {
            val page = h.history(nodeId, next, historyPage(), filter())
            items.addAll(page.items.filter { new -> items.none { it.session.id == new.session.id } })
            next = page.next
            model.projects.saw(page.items.map { it.session })
        } finally {
            loading = false
        }
    }

    /** How many there are, for the home's line. */
    suspend fun countAll() {
        all = runCatching { conn.connection?.countSessions("", "", null, SessionFilter("", emptyMap()), emptyList())?.total?.toInt() }.getOrNull() ?: return
    }

    /** The labels that a choice is offered by: the project, those that are on, and those that sessions known here carry. */
    private fun keys(): List<String> {
        (conn.sessions + items.map { it.session }).flatMapTo(carried) { it.labels.keys }
        return (listOf(PROJECT) + labels.keys + carried.sorted()).distinct().take(16)
    }
    private val carried = HashSet<String>()

    fun clear() { nodeId = ""; launcher = ""; project = null; live = null; person = ""; labels = emptyMap() }

    fun drop(s: SessionInfo) {
        items.removeAll { it.session.id == s.id }
        hits.removeAll { it.session.id == s.id }
    }

    private fun <T> MutableList<T>.replaceAll(with: List<T>) { clear(); addAll(with) }
}

/** One of the filters: what it is called, what is on, what there is to choose from, each with what one would get, and how it is taken off. */
private class Sift(val name: String, val on: String?, val choices: List<Choice>, val off: () -> Unit) {
    /** What one gets without it. */
    val without: Int? get() = choices.sumOf { it.n ?: return null }
}

private class Choice(val name: String, val n: Int?, val on: Boolean, val seal: Pair<String, SealKind>? = null, val note: String = "", val pick: () -> Unit)

@Composable
private fun sifts(e: Earlier, model: AgentsModel): List<Sift> {
    val conn = model.conn
    val c = e.counts
    val you = conn.you
    fun List<Choice>.ranked() = sortedByDescending { it.n ?: 0 }
    val projects = c?.labels?.firstOrNull { it.key == PROJECT }
    val names = (projects?.values?.map { it.value } ?: model.projects.names()) + listOfNotNull(e.project?.takeIf { it.isNotEmpty() })
    val known = (c?.launchers.orEmpty().map { it.value } + conn.sessions.map { it.launchedBy } + e.launcher).filter { ':' in it && !it.startsWith("node:") && !it.startsWith("session:") && it != you && !it.endsWith(":") }.distinct()
    fun by(l: String) = c?.let { countedBy(it.launchers, filterLauncher(SessionsFilter(launcher = l), you)).toInt() }
    fun from(l: String, name: String, note: String = "", seal: Pair<String, SealKind>? = null) = Choice(name, by(l), e.launcher == l, seal, note) { e.launcher = l }
    return listOfNotNull(
        Sift(
            "project", e.project?.ifEmpty { "without a project" },
            (names.distinct().map { v -> Choice(v, c?.let { projects?.values?.firstOrNull { it.value == v }?.sessions?.toInt() ?: 0 }, e.project == v) { e.project = v } } +
                Choice("without one", c?.let { projects?.without?.toInt() ?: 0 }, e.project == "") { e.project = "" }).ranked(),
        ) { e.project = null },
        Sift(
            "machine", e.nodeId.ifEmpty { null }?.let { conn.node(it)?.name ?: "a gone machine" },
            conn.nodes.map { n -> Choice(n.appName.ifEmpty { n.name }, c?.let { it.nodes.firstOrNull { v -> v.value == n.id }?.sessions?.toInt() ?: 0 }, e.nodeId == n.id, n.name to SealKind.Machine) { e.nodeId = n.id } }.ranked(),
        ) { e.nodeId = "" }.takeIf { conn.nodes.size > 1 || e.nodeId.isNotEmpty() },
        Sift(
            "begun by", e.launcher.ifEmpty { null }?.let { l -> when (l) { FILTER_YOU -> "this phone"; "node:" -> "hand"; "session:" -> "another session"; else -> launcherLabel(l, you) } },
            (listOf(
                from(FILTER_YOU, "this phone", seal = you.removePrefix("client:").ifEmpty { null }?.let { it to SealKind.Client }),
                from("node:", "by hand at a machine"), from("session:", "another session"),
            ) + known.map { l -> from(l, launcherLabel(l, you), seal = if (l.startsWith("client:")) l.removePrefix("client:") to SealKind.Client else null) }).ranked(),
        ) { e.launcher = "" },
        Sift(
            "now", e.live?.let { if (it) "live" else "ended" },
            listOf(Choice("live", c?.live?.toInt(), e.live == true) { e.live = true }, Choice("ended", c?.ended?.toInt(), e.live == false) { e.live = false }),
        ) { e.live = null },
        Sift("person", e.person.ifEmpty { null }, c?.persons.orEmpty().map { v -> Choice(v.value.ifEmpty { "nobody" }, v.sessions.toInt(), e.person == v.value, v.value to SealKind.Person) { e.person = v.value } }) { e.person = "" }
            .takeIf { it.choices.size > 1 || it.on != null },
    ) + (c?.labels.orEmpty().filter { it.key != PROJECT && it.values.isNotEmpty() }.map { it.key } + e.labels.keys).distinct().map { k ->
        val l = c?.labels?.firstOrNull { it.key == k }
        // Taken off, those without the label are back too.
        Sift(k, e.labels[k], l?.values.orEmpty().map { v -> Choice(v.value, v.sessions.toInt(), e.labels[k] == v.value) { e.labels += k to v.value } }.ranked()) { e.labels -= k }
    }
}

/** Those of which every session has one, so that the sum of their choices is what there is without them. */
private val COUNTED = listOf("project", "machine", "begun by", "now", "person")

/** What there is without it, in words. */
private fun Sift.anyway(): String = when (name) { "project" -> if (on == "without a project") "those with one too" else "of any project"; "machine" -> "on any machine"; "begun by" -> "begun by anyone"; "now" -> "live or ended"; "person" -> "anybody's"; else -> "whatever its $name" }

/** What a filter that is on is called where it stands alone. */
private fun Sift.said(): String = when (name) { "begun by" -> "by $on"; "person" -> "of $on"; "project", "machine", "now" -> on.orEmpty(); else -> "$name=$on" }

/** The earlier sessions, live ones among them (docs/design, *Earlier sessions*): all of them, the newest first, under a line to find
 *  one by its words, and behind one button what narrows them. A row opens the session, at the words that were looked for; an ended
 *  one can be resumed there (ADR-0036), and is deleted with a long press. Those without a project can be given one, several at a
 *  time. [here] is the session that stands beside the list, unfolded. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun HistoryScreen(model: AgentsModel, snackbar: SnackbarHostState, back: () -> Unit, here: SessionInfo? = null, openSession: (SessionInfo, words: String?) -> Unit) {
    val conn = model.conn
    val projects = model.projects
    val e = model.earlier
    val p = paint
    var deleting by remember { mutableStateOf<SessionInfo?>(null) }
    var sifting by remember { mutableStateOf(false) }
    // Sessions being chosen for a project, and whether it is asked for.
    val chosen = remember { mutableStateListOf<Pair<String, String>>() }
    var choosing by remember { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    val connected = conn.link == Link.Connected
    val asked = e.asked
    LaunchedEffect(connected) { if (connected) projects.load() }
    // A live session that comes or goes is one of them. While one writes, a moment after the last letter.
    LaunchedEffect(asked, connected, conn.sessions.size) {
        if (!connected) return@LaunchedEffect
        if (e.query != e.searched) delay(250)
        e.load()
    }
    // What a filter leaves out is not chosen.
    LaunchedEffect(e.project) { if (e.project != "") { choosing = false; chosen.clear() } }
    // Another question begins at the head of its answer.
    val was = remember { arrayOf(asked) }
    LaunchedEffect(asked) { if (was[0] != asked) { was[0] = asked; e.list.scrollToItem(0) } }
    val sifts = sifts(e, model)
    val on = sifts.filter { it.on != null }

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
        ) { if (!picks) openSession(s, null) else if (!chosen.remove(key)) chosen.add(key) }
    }

    Column(Modifier.fillMaxSize()) {
        PageHead("earlier sessions", Pane.History, back)
        FindBar(e, on.size) { sifting = true }
        if (on.isNotEmpty()) FlowRow(Modifier.fillMaxWidth().padding(start = Guide.Margin, end = Guide.Right, top = 12.dp, bottom = 9.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (x in on) Row(Modifier.background(p.rule).press("Take it off", onClick = x.off).heightIn(min = 36.dp).padding(start = 10.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Words(x.said(), color = if (x.on == "without a project") p.attention else p.text)
                Glyph("close", p.textDim, Modifier.padding(start = 10.dp).size(12.dp))
            }
        }
        Box(Modifier.weight(1f)) {
            val finds = e.query.isNotEmpty()
            val n = if (finds) e.hits.size else e.items.size
            // What is on its way is not "nothing".
            val settled = !e.loading && e.searched == e.query && e.error == null
            LazyColumn(state = e.list, contentPadding = PaddingValues(top = if (on.isEmpty()) 9.dp else 0.dp, bottom = 24.dp), modifier = Modifier.fillMaxSize()) {
                if (n > 0 || !settled) item(key = "many") {
                    val total = e.counts?.total?.toInt()
                    val said = when {
                        e.error != null -> e.error!!
                        !connected && n == 0 -> "What there is, ${conn.hubName} knows."
                        !settled && n == 0 -> "one moment"
                        finds && (total ?: n) == 1 -> "1 says it"
                        finds -> "${total ?: n} say it" + if (total != null && total > n) ", the $n best" else ", the best first"
                        total == null -> "the newest first"
                        on.isEmpty() -> "all $total, the newest first"
                        else -> "$total" + (e.all?.let { " of $it" } ?: "") + ", the newest first"
                    }
                    Lines(foot = 11.dp, hang = true) { Line(Modifier.step(25.dp)) { Words(said, color = if (e.error != null) p.bad else p.textSoft, lines = 3) } }
                }
                if (n == 0 && settled && connected) item(key = "none") { Nothing(e, on) }
                if (e.project == "" && !finds && n > 0) item(key = "give") {
                    if (!choosing) Acts(Modifier.padding(bottom = 8.dp)) { Ask("give them a project") { choosing = true } }
                    else Lines(foot = 9.dp, hang = true) { Line(Modifier.step(20.dp), end = { Quiet("stop") { choosing = false; chosen.clear() } }) { Words("which belong together?", color = p.textSoft) } }
                }
                if (finds) items(e.hits, key = { "s" + it.session.nodeId + it.session.id }) { hit ->
                    CompositionLocalProvider(LocalFind provides e.query) { FoundRow(hit, conn.whoBegan(hit.session), conn.node(hit.session.nodeId)?.name ?: "a gone machine") { openSession(hit.session, e.query) } }
                } else {
                    for (d in historyDays(e.items, System.currentTimeMillis(), offsetSeconds())) {
                        item(key = "d${d.date}") { Lines(foot = 9.dp, hang = true) { Line(Modifier.step(24.dp)) { Words(d.label.lowercase(), color = p.textDim) } } }
                        for (g in d.groups) for ((i, h) in (listOf(g.item) + g.continued).withIndex()) item(key = "h" + h.session.nodeId + h.session.id) {
                            // A name or Claude Code's title, else the first prompt, else the folder.
                            Past(h.session, h.session.title.ifBlank { h.title.ifEmpty { if (i > 0) "continued" else h.session.name() } }, h.costUsd, continued = i > 0)
                        }
                    }
                    if (e.more && n > 0) item(key = "older") {
                        // The next ones come before one is at the end.
                        LaunchedEffect(e.items.size) { e.older() }
                        Lines(foot = 13.dp, hang = true) { Line(Modifier.step(20.dp)) { Words("one moment", color = p.textDim) } }
                    }
                }
            }
            Notices(snackbar, Modifier.align(Alignment.BottomCenter))
        }
        if (choosing) Ends("give ${if (chosen.isEmpty()) "them" else "${chosen.size}"} a project", enabled = chosen.isNotEmpty(), felt = false) { asking = true }
    }
    if (sifting) SiftSheet(e, sifts) { sifting = false }
    if (asking) {
        val rows = e.items.map { it.session }.filter { (it.nodeId to it.id) in chosen }
        // Those of the folder most of them ran in.
        val choices = rows.groupBy { it.nodeId to it.cwd }.maxByOrNull { it.value.size }?.value?.first()?.let { projects.choices(it.nodeId, it.cwd, it.gitBranch) }.orEmpty()
        val scope = rememberCoroutineScope()
        ProjectSheet(projects, "", choices, "What ${if (chosen.size == 1) "this session belongs" else "these ${chosen.size} sessions belong"} to.", dismiss = { asking = false }) { name ->
            // They are among these no more; what could not be given stays chosen.
            projects.give(chosen.toList(), name) { failed ->
                scope.launch { e.load() }
                chosen.clear()
                chosen.addAll(failed)
                choosing = failed.isNotEmpty()
            }
        }
    }
    deleting?.let { s ->
        DeleteDialog(s.title(), dismiss = { deleting = null }) {
            deleting = null
            model.deleteSession(s) { e.drop(s) }
        }
    }
}

/** The line that one finds a session by, and beside it the button to the filters with how many are on. The keyboard waits. */
@Composable
private fun FindBar(e: Earlier, on: Int, sift: () -> Unit) {
    val p = paint
    val focus = remember { FocusRequester() }
    Column(Modifier.background(p.surface)) {
        Box(Modifier.fillMaxWidth().height(1.dp).background(p.textSoft))
        Row(Modifier.heightIn(min = 55.dp * grown), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f).press("Find") { focus.requestFocus() }) {
                Lines(foot = 0.dp) {
                    Line(Modifier.step(20.dp), sign = { GlyphSign("find", p.text) }, end = if (e.words.text.isEmpty()) null else ({ GlyphButton("close", "Clear the words", p.textSoft, after = 4.dp, modifier = Modifier.beside()) { e.words = TextFieldValue("") } })) {
                        Writing(e.words, { e.words = it.copy(text = it.text.replace("\n", "")) }, e.all?.let { "find in $it sessions" } ?: "find a session", Modifier.focusRequester(focus), lines = 1, waits = false)
                    }
                }
            }
            Row(
                Modifier.press("Choose what is shown", onClick = sift).heightIn(min = 55.dp * grown).padding(start = 14.dp, end = Guide.Right).semantics(mergeDescendants = true) { if (on > 0) contentDescription = "$on filters are on" },
                verticalAlignment = Alignment.CenterVertically,
            ) {
                // On the line of the words beside it.
                Glyph("sift", if (on > 0) p.text else p.textSoft, Modifier.padding(top = 8.dp))
                if (on > 0) Words("$on", Modifier.padding(start = 6.dp, top = 8.dp), strong = true)
            }
        }
    }
}

/** Nothing is there: what stands in the way can be taken off, with what one gets then. */
@Composable
private fun Nothing(e: Earlier, on: List<Sift>) {
    val p = paint
    Lines(Modifier.padding(top = 12.dp), foot = 13.dp, hang = true) {
        Line(Modifier.step(28.dp)) { Words(if (e.query.isEmpty()) "There are none." else "Nothing like that.", strong = true) }
        if (e.query.isNotEmpty()) Line(Modifier.step(22.dp)) { Words("Every word has to be there: in a title, a folder, or what was said.", color = p.textSoft, lines = 4) }
    }
    // What would still give nothing is no way out.
    val ways = on.map { x -> x to if (x.name in COUNTED) x.without else null }.filter { (_, n) -> n != 0 }
    for ((x, n) in ways) Act(x.anyway(), n?.let { "$it" }.orEmpty(), icon = "close", onClick = x.off)
    if (e.query.isNotEmpty() && ways.isEmpty()) Act("clear the words", icon = "close") { e.words = TextFieldValue("") }
}

/** The filters, a line each; one opens at a time, its choices under it, the most first. A number is what one gets with a choice in
 *  place of the one that is on, with the others and the words kept. What would give nothing is named in one dim line. */
@Composable
private fun SiftSheet(e: Earlier, sifts: List<Sift>, dismiss: () -> Unit) = Sheet(dismiss) {
    val p = paint
    var open by rememberSaveable { mutableStateOf("project") }
    Lines(foot = 11.dp) {
        Line(Modifier.step(34.dp), end = if (sifts.none { it.on != null }) null else ({ Quiet("take all off") { e.clear() } })) { Words("which sessions", strong = true) }
    }
    Hairline()
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState())) {
        for (x in sifts) {
            val here = x.name == open
            Lines(Modifier.press(if (here) "Fold it" else "Open it") { open = if (here) "" else x.name }, foot = 19.dp) {
                Line(Modifier.step(29.dp), end = { Row {
                    Words(x.on ?: "any", Modifier.widthIn(max = LocalPage.current * 0.5f).alignByBaseline(), color = if (x.on != null) p.text else p.textDim, strong = x.on != null)
                    Glyph(if (here) "up" else "down", p.textDim, Modifier.padding(start = 12.dp, end = Guide.Bearing).beside().alignByBaseline())
                } }) { Words(x.name, color = p.textSoft) }
            }
            if (!here) continue
            val (none, some) = x.choices.partition { it.n == 0 && !it.on }
            if (x.on != null) OneOf("any", "", false, end = { x.without?.takeIf { x.name in COUNTED }?.let { Words("$it", color = p.textDim) } }) { x.off() }
            for (c in some) OneOf(c.name, c.note, c.on, end = { Row {
                if (c.seal != null) Seal(c.seal.first, 18.dp, Modifier.padding(end = 12.dp).beside().alignByBaseline(), kind = c.seal.second)
                if (c.n != null) Words("${c.n}", Modifier.alignByBaseline(), color = p.textDim)
            } }) { c.pick() }
            if (none.isNotEmpty()) Lines(foot = 17.dp, hang = true) { Line(Modifier.step(25.dp)) { Words("none: " + none.joinToString(", ") { shownName(it.name) }, color = p.textDim, lines = 4) } }
            Hairline(Modifier.padding(bottom = 3.dp))
        }
    }
    val total = e.counts?.total?.toInt()
    Ends(if (total == null) "show them" else if (total == 1) "show 1 session" else "show $total sessions", felt = false) { dismiss() }
}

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
