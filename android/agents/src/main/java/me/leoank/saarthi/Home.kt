package me.leoank.saarthi

import android.os.SystemClock
import androidx.compose.animation.core.animate
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.unansweredSays
import uniffi.saarthi_core.Kin
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.Placed
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.pendingFile
import uniffi.saarthi_core.pendingLine
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.agentsSaid
import uniffi.saarthi_core.arrange
import uniffi.saarthi_core.begunBy
import uniffi.saarthi_core.runsWith
import uniffi.saarthi_core.sessionWorking
import uniffi.saarthi_core.shownName
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.zIndex
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.rememberCoroutineScope
import kotlinx.coroutines.launch
import androidx.compose.runtime.derivedStateOf

/** Everything waiting on the person first, then what works, then what is ready (docs/design,
 *  *Agents*): one page that moves between the borders. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    model: AgentsModel,
    snackbar: SnackbarHostState,
    openSession: (SessionInfo) -> Unit,
    openHistory: () -> Unit,
    openSettings: () -> Unit,
    openAccounts: () -> Unit,
) {
    val conn = model.conn
    // A node embedded in an app is the app's (phase PHS-20261126-f3e51h item 16): kept apart
    // from the person's machines and counted on its own.
    val machines = conn.nodes.filter { it.app.isEmpty() }
    var refreshing by remember { mutableStateOf(false) }
    var appsOpen by rememberSaveable { mutableStateOf(false) }
    if (refreshing) {
        LaunchedEffect(Unit) {
            conn.pull()
            delay(600)
            refreshing = false
        }
    }
    Box(Modifier.fillMaxSize()) {
        PullToRefreshBox(isRefreshing = refreshing, onRefresh = { refreshing = true }, modifier = Modifier.fillMaxSize()) {
            // One list across machines, by what each session needs (phase PHS-20261117-f22kxe
            // item 4). The core arranges it, once for each state of the sessions and not each time the page is made.
            val found by asSeen { arranged(model) }
            val asking = found.asking
            val orphans = found.orphans
            val settling = remember { Settling(SystemClock::uptimeMillis) }
            // The rows over them move them as well.
            settling.show(asking.map { (s, _) -> s.id } + orphans.map { it.id })
            // While a finger is on the list, each row keeps its place.
            var held by remember { mutableStateOf(false) }
            val listed = remember { arrayOfNulls<Listed>(1) }
            // Compared by what it says: a list makes all its rows anew for another one that says the same.
            val now by remember { derivedStateOf(structuralEqualityPolicy()) { listed[0]?.takeIf { held } ?: found.also { listed[0] = it } } }
            val ours = found.ours
            val list = rememberLazyListState()
            // The first in view may be the one that walks: the page does not go with it.
            val sections = now.sections()
            val before = remember { arrayOf(sections) }
            // Kept here, as a row is made anew in another section.
            val walking = remember { mutableStateListOf<Any>() }
            val signs = remember { HashMap<Any, Sign>() }
            val scope = rememberCoroutineScope()
            SideEffect {
                val first = list.layoutInfo.visibleItemsInfo.firstOrNull()?.key
                if (first in before[0] && before[0][first] != sections[first]) list.requestScrollToItem(list.firstVisibleItemIndex, list.firstVisibleItemScrollOffset)
                for ((row, was) in before[0]) if (row in sections && sections[row] != was) scope.launch {
                    walking += row
                    try { animate(0f, 1f, animationSpec = Moves.of(Tokens.Motion.Walk)) { _, _ -> } } finally { walking -= row }
                }
                before[0] = sections
            }
            WhileShown(conn.link, conn.sessions.size) { if (conn.link == Link.Connected) model.earlier.countAll() }
            LazyColumn(Modifier.fillMaxSize().touched { held = it }, list, PaddingValues(bottom = 15.dp)) {
                item(key = "top") {
                    val near = conn.claudeTokens.filter { it.fiveHourPct != null }.maxByOrNull { it.fiveHourPct!! }
                    PageTop(near?.let { (it.fiveHourPct!! / 100).toFloat() }, near?.name.orEmpty(), openAccounts)
                }
                item(key = "shown") { Shown(model, ours.size, machines, openSettings) }
                if (now.asking.isNotEmpty() || now.orphans.isNotEmpty()) {
                    item(key = "waiting") { Section(Pane.NeedsYou, now.asking.size + now.orphans.size, Modifier.walks(this)) }
                    items(now.asking, key = { (s, _) -> rowKey(s) }) { (s, at) ->
                        val asks = model.pendingFor(s).minByOrNull { it.createdMs }
                        val walks = Modifier.walks(this, rowKey(s) in walking)
                        if (asks != null) SessionRow(model, s, at, Sign.NeedsYou, asks.createdMs, askLine(asks), pendingFile(asks), walks, signs) { openSession(s) }
                        // Answered under the finger.
                        else SessionRow(model, s, at, if (sessionWorking(s)) Sign.Works else Sign.Ready, s.startedMs, now(s), modifier = walks, signs = signs) { openSession(s) }
                    }
                    items(now.orphans, key = { "p" + it.id }) { p ->
                        PendingCard(model, p, conn.node(p.nodeId)?.name.orEmpty(), settling, Modifier.padding(bottom = 16.dp), headline = false, niche = false)
                    }
                }
                for ((pane, list) in listOf(Pane.Working to now.working, Pane.Ready to now.ready)) {
                    if (list.isEmpty()) continue
                    item(key = "t$pane") { Section(pane, list.size, Modifier.walks(this)) }
                    items(list, key = { (s, _) -> rowKey(s) }) { (s, at) ->
                        val waits = waitsNow(s)
                        SessionRow(model, s, at, if (waits != null) Sign.Waits else if (sessionWorking(s)) Sign.Works else Sign.Ready, s.startedMs, waits?.let { w -> "waits for its turn" + conn.whoWaits(w)?.let { " at $it's quota" }.orEmpty() } ?: now(s), modifier = Modifier.walks(this, rowKey(s) in walking), signs = signs) { openSession(s) }
                    }
                }
                if (ours.isEmpty() && found.waiting == 0) item(key = "quiet") { if (conn.link == Link.Connected) Nobody(model) else Away(model) }
                item(key = "line") { Hairline(Modifier.walks(this).padding(top = 19.dp)) }
                if (now.theirs.isNotEmpty()) {
                    // The filter may have asked for just these.
                    val open = appsOpen || ours.isEmpty() && model.filter.count() > 0
                    item(key = "apps") {
                        val working = now.theirs.count { (s, _) -> sessionWorking(s) }
                        Lines(Modifier.walks(this).press(if (open) "Fold them" else "Show what apps run") { appsOpen = !open }, foot = 19.dp) {
                            Line(Modifier.step(29.dp), sign = { GlyphSign(if (open) "down" else "next", paint.textDim) }, end = { Words("${now.theirs.size}" + if (working > 0) ", $working at work" else "", color = paint.textDim) }) {
                                Words("begun by " + now.theirs.map { (s, _) -> conn.appOf(s) }.distinct().sorted().joinToString(", "), color = paint.textSoft)
                            }
                        }
                    }
                    if (open) items(now.theirs, key = { (s, _) -> rowKey(s) }) { (s, at) -> SessionRow(model, s, at, if (sessionWorking(s)) Sign.Works else Sign.Ready, s.startedMs, now(s), modifier = Modifier.walks(this)) { openSession(s) } }
                }
                item(key = "earlier") {
                    Act("find an earlier session", model.earlier.all?.let { "$it" }.orEmpty(), icon = "find", modifier = Modifier.walks(this), onClick = openHistory)
                }
            }
            Notices(snackbar, Modifier.align(Alignment.BottomCenter))
        }
    }
}

/** The list as the core arranges it, for every client: the longest waiting first, then by family. */
private fun arranged(model: AgentsModel): Listed {
    val conn = model.conn
    val all = conn.sessions
    val live = all.filter { model.inScope(it.nodeId, it) }
    val waiting = conn.pending.filter { p ->
        model.inScope(p.nodeId, conn.sessions.firstOrNull { it.id == p.sessionId && it.nodeId == p.nodeId })
    }
    // What an app runs is the app's: out of the way of the person's own, unless it asks for something.
    val (ours, apps) = live.partition { conn.appOf(it).isEmpty() }
    val byId = all.associateBy { it.id }
    fun order(of: List<SessionInfo>) = of.mapTo(HashSet()) { it.id }.let { shown -> arrange(all.map { s ->
        val asks = model.pendingFor(s).minOfOrNull { it.createdMs.coerceAtLeast(1) } ?: 0
        Kin(s.id, s.title(), s.launchedBy, shownName(s.launcherTitle), s.startedMs, sessionWorking(s), s.id in shown, asks)
    }) }
    fun rows(of: List<Placed>) = of.mapNotNull { at -> byId[at.id]?.let { it to at } }
    val order = order(ours + apps.filter { model.pendingFor(it).isNotEmpty() })
    return Listed(
        ours, waiting.size, rows(order.needs),
        // Only a request whose session this phone does not know shows here in full.
        waiting.filter { p -> live.none { it.id == p.sessionId && it.nodeId == p.nodeId } },
        rows(order.working), rows(order.ready), if (apps.isEmpty()) emptyList() else order(apps).let { rows(it.working + it.ready) },
    )
}

/** The list as it is arranged; [ours] are the person's own, and so many requests are [waiting]. */
private data class Listed(val ours: List<SessionInfo>, val waiting: Int, val asking: List<Pair<SessionInfo, Placed>>, val orphans: List<PendingInfo>, val working: List<Pair<SessionInfo, Placed>>, val ready: List<Pair<SessionInfo, Placed>>, val theirs: List<Pair<SessionInfo, Placed>>) {
    /** Which section each row is in, by its key. */
    fun sections(): Map<Any, Int> = listOf(asking, working, ready).flatMapIndexed { i, rows -> rows.map { (s, _) -> rowKey(s) to i } }.toMap()
}

/** A session is one row, whatever section it is in. */
private fun rowKey(s: SessionInfo): Any = "s" + s.nodeId + s.id

/** An item of the list, which walks where it comes to stand next, [over] the others if it changes its section. */
@Composable
private fun Modifier.walks(item: LazyItemScope, over: Boolean = false): Modifier {
    val ground = paint.ground
    return with(item) { animateItem(Moves.of(Tokens.Motion.Fade), Moves.of(Tokens.Motion.Walk), Moves.of(Tokens.Motion.Fade)) }
        .zIndex(if (over) 1f else 0f).drawBehind { if (over) drawRect(ground) }
}

/** Says when a finger is on it and when none is any more, and takes nothing. */
private fun Modifier.touched(on: (Boolean) -> Unit): Modifier = pointerInput(Unit) {
    awaitEachGesture {
        awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
        on(true)
        try { while (awaitPointerEvent(PointerEventPass.Final).changes.any { it.pressed }) Unit } finally { on(false) }
    }
}

/** What the list shows, how many and of which machines, and the arrow to choose; while the hub
 *  is not there, that. */
@Composable
private fun Shown(model: AgentsModel, live: Int, machines: List<NodeInfo>, openSettings: () -> Unit) {
    val conn = model.conn
    val p = paint
    var open by rememberSaveable { mutableStateOf(false) }
    val filtered = model.filter.count() > 0
    val down = conn.link == Link.Disconnected
    fun many(n: Int, what: String) = "$n $what" + if (n == 1) "" else "s"
    val text = when {
        down -> "not connected, see settings"
        conn.link == Link.Connecting -> "connecting to ${conn.hubName}"
        conn.reconnecting -> "reconnecting to ${conn.hubName}"
        filtered -> "$live of ${conn.sessions.size}: " + filterSummary(model).joinToString(", ")
        else -> (when (live) { 0 -> "no sessions, "; 1 -> "1 session, "; else -> "all $live sessions, " }) + "${machines.count { it.connected }} of ${many(machines.size, "machine")}"
    }
    Box {
        Lines(Modifier.reach("Choose what is shown", below = true) { if (down) openSettings() else open = true }, foot = 13.dp) {
            Line(Modifier.step(25.dp), sign = { GlyphSign("sift", p.textDim) }, end = { Glyph(if (down) "next" else "down", p.textDim, Modifier.padding(end = Guide.Bearing).alpha(if (filtered) 0f else 1f).beside()) }) {
                Words(text, color = if (down) p.bad else if (filtered) p.text else p.textSoft, lines = 2)
            }
        }
        // While it chooses, the cross that shows everything again takes the arrow's place.
        if (filtered) GlyphButton("close", "Show every session", p.textSoft, modifier = Modifier.align(Alignment.TopEnd).padding(top = 10.dp).lineHigh()) { model.changeFilter(SessionsFilter()) }
    }
    FilterSheet(model, { open }) { open = false }
}

/** A section's headline with the air that belongs to it: 52 from the last baseline over it. */
@Composable
private fun Section(pane: Pane, count: Int, modifier: Modifier) = Headline(pane, modifier.padding(top = 19.dp, bottom = 20.dp), note = "$count")

/** The hub has not answered since the app started, so nothing is known of its sessions. */
@Composable
private fun Away(model: AgentsModel) {
    val conn = model.conn
    val down = conn.link == Link.Disconnected
    Lines(Modifier.padding(top = 19.dp), foot = 13.dp) {
        Line(Modifier.step(15.dp)) {
            Words(
                if (down) "What the sessions do is not known until ${conn.hubName} answers. They go on meanwhile." else "waiting for ${conn.hubName}",
                color = paint.textSoft, lines = 4,
            )
        }
        val why = conn.connectError
        if (down && !why.isNullOrBlank()) Line(Modifier.step(28.dp)) { Words(why, color = paint.textDim, lines = 4) }
    }
    if (down) Act("try again", icon = "enter", onClick = conn::connect)
}

/** Nobody waits and nobody works. */
@Composable
private fun Nobody(model: AgentsModel) {
    val p = paint
    Headline(Pane.AllQuiet, Modifier.padding(top = 19.dp))
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Monastery(Modifier.padding(top = 72.dp, bottom = 32.dp))
        Words(
            when {
                model.conn.nodes.isEmpty() -> "No machine yet. Invite one on the hub's page: it joins by the link that you get there."
                model.filter.count() > 0 -> "No live session passes the filter."
                else -> "Nobody is waiting for you."
            },
            Modifier.padding(horizontal = Guide.BroadText),
            color = p.textSoft,
            lines = 5,
        )
    }
}

@Composable
private fun SessionRow(model: AgentsModel, s: SessionInfo, at: Placed, sign: Sign, sinceMs: Long, said: String, file: String? = null, modifier: Modifier = Modifier, signs: HashMap<Any, Sign>? = null, open: () -> Unit) = SessionLines(
    modifier = modifier,
    was = signs?.let { all -> remember { all[rowKey(s)] }.also { SideEffect { all[rowKey(s)] = sign } } },
    page = pageOf(s.nodeId, s.id),
    // Its line ends with the file, which has a place of its own.
    said = said.removeSuffix(file.orEmpty()).trimEnd(),
    file = file.orEmpty(),
    sign = sign,
    title = s.title(),
    age = shortAge(sinceMs),
    machine = model.conn.node(s.nodeId)?.name ?: "a gone machine",
    place = s.where(),
    // The account it runs under (ADR-0086), and which agent it is where that is not Claude.
    account = runsWith(s),
    by = at.by,
    depth = at.depth.toInt(),
    onClick = open,
)

/** What a request asks, on one line: the question, or the tool and what it would act on. */
private fun askLine(p: PendingInfo): String =
    p.questions.firstOrNull()?.question?.let { "asks: ${shownName(it)}" }
        ?: "allow ${pendingLine(p).removePrefix("Bash  ")}"

/** That its model does not answer; how many agents work while Claude waits for them, else what it said last. */
private fun now(s: SessionInfo): String = s.unanswered?.let { unansweredSays(it, System.currentTimeMillis()) } ?: if (s.busy) lastLine(s) else agentsSaid(s.agents).ifEmpty { lastLine(s) }

/** The opening of the last reply, without its Markdown. */
private fun lastLine(s: SessionInfo): String = plainText(s.lastReply).replace(Regex("(^| )[#>]+ "), " ").trim().ifEmpty { "no reply yet" }

/** The session that started this one, while it runs and this phone may see it. */
internal fun Connection.starterOf(s: SessionInfo): SessionInfo? =
    if (s.launchedBy.startsWith("session:")) sessions.firstOrNull { it.id == s.launchedBy.removePrefix("session:") } else null

/** By whom it was begun where that is no person: `from Prepare release 2.4`, `by notes`; else empty. */
internal fun Connection.whoBegan(s: SessionInfo): String = begunBy(s.launchedBy, starterOf(s)?.title() ?: shownName(s.launcherTitle))

/** Those a session started that run, as the list has them. */
@Composable
internal fun StartedSheet(model: AgentsModel, started: List<SessionInfo>, dismiss: () -> Unit, open: (SessionInfo) -> Unit) = Sheet(dismiss) {
    Lines(foot = 13.dp) { Line(Modifier.step(34.dp), end = { Words("live", color = paint.textDim) }) { Words("started from here", strong = true) } }
    Hairline()
    Column(Modifier.verticalScroll(rememberScrollState()).padding(top = 10.dp, bottom = 16.dp)) {
        for (s in started) {
            val asks = model.pendingFor(s).minByOrNull { it.createdMs }
            val sign = if (asks != null) Sign.NeedsYou else if (sessionWorking(s)) Sign.Works else Sign.Ready
            SessionRow(model, s, Placed(s.id, 0u, ""), sign, asks?.createdMs ?: s.startedMs, asks?.let(::askLine) ?: now(s), asks?.let(::pendingFile)) { open(s) }
        }
    }
}
