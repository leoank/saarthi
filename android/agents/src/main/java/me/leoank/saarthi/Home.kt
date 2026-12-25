package me.leoank.saarthi

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.PendingInfo
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.SessionsFilter
import uniffi.saarthi_core.sessionWorking

/** Everything waiting on the person first, then what works, then what is ready (docs/design,
 *  *Agents*): one page that moves between the borders, and under it the line a new session is
 *  begun on. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    model: AgentsModel,
    snackbar: SnackbarHostState,
    openSession: (SessionInfo) -> Unit,
    spawned: (nodeId: String, sessionId: String) -> Unit,
    openHistory: () -> Unit,
    openSettings: () -> Unit,
    openAccounts: () -> Unit,
) {
    val conn = model.conn
    var beginning by rememberSaveable { mutableStateOf(false) }
    // A node embedded in an app is the app's (phase PHS-20261126-f3e51h item 16): kept apart
    // from the person's machines, counted on its own and not offered for a new session.
    val machines = conn.nodes.filter { it.app.isEmpty() }
    val spawnable = machines.filter { it.connected && it.spawnRoots.isNotEmpty() }
    var refreshing by remember { mutableStateOf(false) }
    if (refreshing) {
        LaunchedEffect(Unit) {
            conn.pull()
            delay(600)
            refreshing = false
        }
    }
    Box(Modifier.fillMaxSize().imePadding()) {
        PullToRefreshBox(isRefreshing = refreshing, onRefresh = { refreshing = true }, modifier = Modifier.fillMaxSize().padding(bottom = if (spawnable.isEmpty()) 0.dp else RISING * grown)) {
            // One list across machines, by what each session needs (phase PHS-20261117-f22kxe
            // item 4).
            val live = conn.sessions.filter { model.inScope(it.nodeId, it) }
            val waiting = conn.pending.filter { p ->
                model.inScope(p.nodeId, conn.sessions.firstOrNull { it.id == p.sessionId && it.nodeId == p.nodeId })
            }
            // The one that has waited longest first.
            val asking = live.filter { model.pendingFor(it).isNotEmpty() }.sortedBy { s -> model.pendingFor(s).minOf { it.createdMs } }
            val working = live.filter { sessionWorking(it) && it !in asking }.sortedByDescending { it.startedMs }
            val ready = live.filter { !sessionWorking(it) && it !in asking }.sortedByDescending { it.startedMs }
            // Only a request whose session this phone does not know shows here in full.
            val orphans = waiting.filter { p -> live.none { it.id == p.sessionId && it.nodeId == p.nodeId } }
            LazyColumn(contentPadding = PaddingValues(bottom = 15.dp), modifier = Modifier.fillMaxSize()) {
                item(key = "top") {
                    val near = conn.claudeTokens.filter { it.fiveHourPct != null }.maxByOrNull { it.fiveHourPct!! }
                    PageTop(near?.let { (it.fiveHourPct!! / 100).toFloat() }, near?.name.orEmpty(), openAccounts)
                }
                item(key = "shown") { Shown(model, live.size, machines, openSettings) }
                if (asking.isNotEmpty() || orphans.isNotEmpty()) {
                    item(key = "waiting") { Section(Pane.NeedsYou, asking.size + orphans.size) }
                    items(asking, key = { "a" + it.nodeId + it.id }) { s ->
                        val asks = model.pendingFor(s).minBy { it.createdMs }
                        SessionRow(model, s, Sign.NeedsYou, asks.createdMs, askLine(asks)) { openSession(s) }
                    }
                    items(orphans, key = { "p" + it.id }) { p ->
                        PendingCard(model, p, conn.node(p.nodeId)?.name.orEmpty(), Modifier.padding(bottom = 16.dp), headline = false, niche = false)
                    }
                }
                for ((pane, sign, list) in listOf(Triple(Pane.Working, Sign.Works, working), Triple(Pane.Ready, Sign.Ready, ready))) {
                    if (list.isEmpty()) continue
                    item(key = "t$pane") { Section(pane, list.size) }
                    items(list, key = { "s" + it.nodeId + it.id }) { s ->
                        SessionRow(model, s, sign, s.startedMs, lastLine(s)) { openSession(s) }
                    }
                }
                if (live.isEmpty() && waiting.isEmpty()) item(key = "quiet") { if (conn.link == Link.Connected) Nobody(model) else Away(model) }
                item(key = "earlier") {
                    Hairline(Modifier.padding(top = 19.dp))
                    Act("earlier sessions", "search", icon = "find", onClick = openHistory)
                }
            }
            Notices(snackbar, Modifier.align(Alignment.BottomCenter))
        }
        if (spawnable.isNotEmpty()) NewSession(model, spawnable, beginning, { beginning = it }, spawned)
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
        filtered -> "$live of ${conn.sessions.size}: " + filterSummary(model, withRepo = true).joinToString(", ")
        else -> (when (live) { 0 -> "no sessions, "; 1 -> "1 session, "; else -> "all $live sessions, " }) + "${machines.count { it.connected }} of ${many(machines.size, "machine")}"
    }
    Box {
        Lines(Modifier.press("Choose what is shown") { if (down) openSettings() else open = true }, foot = 13.dp) {
            Line(Modifier.step(25.dp), sign = { GlyphSign("prompt", p.textDim) }, end = { Glyph(if (down) "next" else "down", p.textDim, Modifier.padding(end = Guide.Bearing).alpha(if (filtered) 0f else 1f).beside()) }) {
                Words(text, color = if (down) p.bad else if (filtered) p.text else p.textSoft, lines = 2)
            }
        }
        // While it chooses, the cross that shows everything again takes the arrow's place.
        if (filtered) GlyphButton("close", "Show every session", p.textSoft, modifier = Modifier.align(Alignment.TopEnd).padding(top = 10.dp).lineHigh()) { model.changeFilter(SessionsFilter()) }
    }
    if (open) FilterSheet(model, withRepo = true) { open = false }
}

/** A section's headline with the air that belongs to it: 52 from the last baseline over it. */
@Composable
private fun Section(pane: Pane, count: Int) = Headline(pane, Modifier.padding(top = 19.dp, bottom = 20.dp), note = "$count")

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
                model.conn.nodes.isEmpty() -> "No machine yet. Start saarthi node on one with this hub's address and a node token."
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
private fun SessionRow(model: AgentsModel, s: SessionInfo, sign: Sign, sinceMs: Long, said: String, open: () -> Unit) = SessionLines(
    sign = sign,
    title = s.title(),
    age = shortAge(sinceMs),
    said = said,
    machine = model.conn.node(s.nodeId)?.name ?: "a gone machine",
    place = s.where(),
    // The account it runs under (ADR-0086).
    account = s.claudeToken.ifEmpty { "own login" },
    onClick = open,
)

/** What a request asks, on one line: the question, or the tool and what it would act on. */
private fun askLine(p: PendingInfo): String =
    p.questions.firstOrNull()?.question?.let { "asks: $it" }
        ?: listOf("allow", p.toolName.takeIf { it != "Bash" || p.summary.isBlank() }.orEmpty(), p.summary.trim().replace('\n', ' ')).filter { it.isNotBlank() }.joinToString(" ")

/** The opening of the last reply, without its Markdown. */
private fun lastLine(s: SessionInfo): String = plainText(s.lastReply).replace(Regex("(^| )[#>]+ "), " ").trim().ifEmpty { "no reply yet" }

/** A new session, begun where the list ends: its line, and the sheet that rises from it with where
 *  the last session was started from here, or the first machine that takes one. */
@Composable
private fun BoxScope.NewSession(model: AgentsModel, spawnable: List<NodeInfo>, open: Boolean, onOpen: (Boolean) -> Unit, spawned: (nodeId: String, sessionId: String) -> Unit) {
    val conn = model.conn
    val c = remember {
        val last = conn.prefs.getString("last_node", null)
        val node = spawnable.firstOrNull { it.id == last } ?: spawnable.first()
        val folder = conn.prefs.getString("last_folder", null)?.takeIf { f -> node.id == last && node.spawnRoots.any { f.startsWith(it) } }
        NewSessionChoice(model, node.id, folder ?: model.spawnDirs(node).first(), model.draft("", ""))
    }
    // The prompt is this person's draft, on the hub too (item 7).
    LaunchedEffect(open) { if (open) model.loadDraft("", "") }
    LaunchedEffect(c.prompt.text) { model.setDraft("", "", c.prompt.text) }
    val remote = conn.drafts["/"]
    LaunchedEffect(remote) {
        if (remote != null && model.draftReplaces("", "", remote.text, c.prompt.text)) c.prompt = TextFieldValue(remote.text, TextRange(remote.text.length))
    }
    val focus = remember { FocusRequester() }
    val away = LocalFocusManager.current
    // A tap is for writing; a drag may be for a look only.
    var write by remember { mutableStateOf(false) }
    LaunchedEffect(open) {
        if (!open) away.clearFocus()
        else if (write) {
            delay(240)
            runCatching { focus.requestFocus() }
        }
        write = false
    }
    Rising(open, onOpen, "Begin a session", opened = { write = true }, line = { far -> NewSessionLine(spawnable.firstOrNull { it.id == c.nodeId }?.name.orEmpty(), far) }) {
        NewSessionForm(c, spawnable, focus) {
            conn.prefs.edit().putString("last_node", c.nodeId).putString("last_folder", c.cwd).apply()
            val node = c.nodeId
            val cwd = c.cwd
            val project = c.projectOr(null)
            conn.spawn(node, cwd, c.prompt.text, c.llm, c.create, c.mode, c.profile, c.token) { id ->
                c.belongs(id, project, node)
                spawned(node, id)
            }
            // Started: the draft is used up (item 7).
            c.started()
            onOpen(false)
        }
    }
}
