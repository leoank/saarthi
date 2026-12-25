package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.typedAnswer

/** One session (docs/design, *A session*): its head, the conversation live as a terminal has it, and
 *  the prompt's pane, or the request's that waits, at the foot. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SessionScreen(
    model: AgentsModel,
    snackbar: SnackbarHostState,
    nodeId: String,
    sessionId: String,
    findFirst: String?,
    back: () -> Unit,
    openHealth: () -> Unit,
    /** Opens what the session changed, where its node lists a service for it (ADR-0095). */
    openChanges: () -> Unit = {},
    /** Opens another session of the same node, by id: one a resume forked into. */
    openSession: (String) -> Unit = {},
    /** Unfolded, with the whole width: its steps may stand beside the conversation. */
    wide: Boolean = false,
    /** Opens a session on any node: one this session was forked into (ADR-0087). */
    openForked: (nodeId: String, sessionId: String) -> Unit = { _, _ -> },
) {
    // Opened by whoever came here (ADR-0076); it streams while this screen shows it.
    val v = model.opened(nodeId, sessionId) ?: return
    DisposableEffect(v) {
        model.shown(v)
        onDispose { model.hidden(v) }
    }
    val live = model.conn.session(nodeId, sessionId)
    val s = live ?: v.session
    val ended = live == null
    val node = model.conn.node(nodeId)?.name ?: "node"
    var menu by remember { mutableStateOf(false) }
    var confirmKill by remember { mutableStateOf(false) }
    var confirmStop by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    var forking by remember { mutableStateOf(false) }
    var pickModel by remember { mutableStateOf(false) }
    var pickMode by remember { mutableStateOf(false) }
    var askProject by remember { mutableStateOf(false) }
    var showShells by remember { mutableStateOf(false) }
    var showUsage by remember { mutableStateOf(false) }
    // Search in this session: the words, null while not searching; which match is shown.
    var find by remember(nodeId, sessionId) { mutableStateOf(findFirst) }
    // Matches count from the oldest; null is the newest, where a search starts, so lines
    // arriving in a live session do not move the one shown.
    var findAt by remember(nodeId, sessionId) { mutableStateOf<Int?>(null) }
    var findCount by remember(nodeId, sessionId) { mutableStateOf(0) }
    val clipboard = LocalClipboardManager.current
    // The session's unsent draft, kept by the model so it outlives this screen.
    var text by remember(nodeId, sessionId) { mutableStateOf(model.draft(nodeId, sessionId)) }
    LaunchedEffect(nodeId, sessionId, text) { model.setDraft(nodeId, sessionId, text) }
    // The draft the hub keeps, typed here or on another client (item 7): it replaces the box
    // unless this one was typed in just now.
    LaunchedEffect(nodeId, sessionId) { model.loadDraft(nodeId, sessionId) }
    val remote = model.conn.drafts["$nodeId/$sessionId"]
    LaunchedEffect(remote) {
        if (remote != null && model.draftReplaces(nodeId, sessionId, remote.text, text)) text = remote.text
    }
    // What was just switched is bright until the next reply has taken it.
    var modeChanged by remember(nodeId, sessionId, s.lastReply) { mutableStateOf(false) }
    var modelChanged by remember(nodeId, sessionId, s.lastReply) { mutableStateOf(false) }
    val steered = s.wrapped || s.spawned

    val reading = remember(v) { Reading() }
    val place = remember(v) { StepsPlace() }
    // The turn whose steps are in the sheet, and its prompt.
    var sheet by remember(v) { mutableStateOf<Pair<ULong, String>?>(null) }
    val beside = wide && model.stepsBeside
    val turn = reading.turn

    CompositionLocalProvider(LocalWrap provides Wrap(model.wrap, model::toggleWrap), LocalWays provides reading.ways) {
        Row(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f)) { Page { Column(Modifier.fillMaxSize()) {
            if (find != null) FindHead(
                find.orEmpty(), { find = it; findAt = null }, findCount, findAt ?: (findCount - 1),
                go = { findAt = it.mod(findCount.coerceAtLeast(1)) },
                close = { find = null },
            ) else Head(
                s.title(),
                when {
                    model.conn.reconnecting -> "reconnecting to ${model.conn.hubName}"
                    ended -> "${s.where()} on $node, ended"
                    else -> "${s.where()} on $node"
                },
                node, others = model.conn.pending.map { it.nodeId to it.sessionId }.distinct().count { it != nodeId to sessionId }, off = ended || model.conn.node(nodeId)?.connected != true, back = back, more = { menu = true },
                // Asked for quietly, and not while something waits on the person.
                project = if (model.projects.of(s).isEmpty() && model.pendingFor(s).isEmpty()) ({ askProject = true }) else null,
            )
            Box(Modifier.weight(1f).padding(bottom = LEDGE)) {
                // *Edit* puts a prompt back on the line, in place of what was there.
                Conversation(
                    model, v, s, Modifier, edit = { text = it },
                    reading = reading, beside = if (beside) ({ place.asked = it }) else null, stays = !model.lineScrolls,
                    steps = if (beside) null else ({ start, prompt -> if (wide) model.showStepsBeside(true) else sheet = start to prompt }),
                    find = find, findAt = findAt, found = { n -> findCount = n; if ((findAt ?: 0) >= n) findAt = null },
                )
                Notices(snackbar, Modifier.align(Alignment.TopCenter))
            }
            // A question its transcript shows open that the hub no longer holds (phase items 26 and 27).
            val waiting = model.pendingFor(s)
            val open = remember(v.version, v.rows) { v.view.openQuestion() }
            if (!ended) CompositionLocalProvider(LocalGround provides WALLED) { Column(Modifier.rises().walls(edgeOf(waiting.isNotEmpty() || open != null))) {
                // A single question waiting takes what is typed as its answer: an option's
                // number, or the person's own words (phase PHS-20261117-f22kxe item 2).
                val asked = waiting.singleOrNull()?.takeIf { typedAnswer(it, "1") != null }
                // What waits on the person stands over the line, not in the scroll.
                val maxBody = (LocalConfiguration.current.screenHeightDp * 0.35f).dp
                waiting.forEachIndexed { i, p -> PendingCard(model, p, null, maxBody = maxBody, prompt = true, edge = i == 0) }
                if (waiting.isEmpty() && open != null) OpenQuestionCard(model, s, open, maxBody = maxBody)
                PromptBar(
                    text, { text = it },
                    stoppable = steered,
                    busy = s.busy,
                    waiting = waiting.isNotEmpty() || open != null,
                    answering = asked != null,
                    outgoing = "${s.nodeId}/${s.id}" in model.outgoing,
                    modelInUse = model.modelOf(s),
                    mode = modeOf(s),
                    suggestion = s.promptSuggestion,
                    // Switched where the node can: spawned, or under saarthi run. A session started
                    // outside it is shown, not switched.
                    pickMode = if (steered) ({ pickMode = true }) else null,
                    pickModel = if (steered) ({ pickModel = true }) else null,
                    modeChanged = modeChanged,
                    modelChanged = modelChanged,
                    reconnecting = model.conn.reconnecting,
                    notSent = model.notSent["${s.nodeId}/${s.id}"],
                    photos = model.photosOf(s),
                    attachPhotos = { model.attach(s, it) },
                    detachPhoto = { model.detach(s, it) },
                    v = v,
                    more = {
                        // Prompts the node holds until this turn ends, oldest first.
                        for (q in model.queueOf(s)) QueuedLine(q, sendNow = { model.unqueue(s, q, true) }, discard = { model.unqueue(s, q, false) })
                        // The shells Claude runs in the background, as Claude Code counts them.
                        if (s.backgroundTasks.isNotEmpty()) ShellsLine(s.backgroundTasks) { showShells = true }
                    },
                    send = {
                        val answer = asked?.let { typedAnswer(it, text) }
                        if (asked != null && answer != null) {
                            model.answer(asked, answer)
                            text = ""
                        } else model.prompt(s, text.trim()) { text = "" }
                    },
                    stop = { confirmStop = true },
                )
            } } else if (model.resumable(s)) Column(Modifier.walls(edgeOf(false))) {
                // Sending resumes the session in place with the text as its next turn.
                PromptBar(
                    text, { text = it },
                    stoppable = false,
                    busy = false,
                    waiting = false,
                    resuming = true,
                    send = { model.resume(s, text.trim(), openSession); text = "" },
                    stop = {},
                )
            }
        } } }
        if (beside) {
            Box(Modifier.width(1.dp).fillMaxHeight().background(paint.rule))
            Box(Modifier.weight(1f)) { Page { if (turn != null) StepsList(v, turn, reading.prompt, s.busy && !ended, place, Modifier.fillMaxSize()) } }
        }
        }
        sheet?.let { (of, prompt) -> Sheet({ sheet = null }) { StepsList(v, of, prompt, s.busy && !ended && of == turn, place, Modifier.fillMaxHeight(0.84f)) { sheet = null } } }
    }

    if (menu) Sheet({ menu = false }) {
        // What a session can be asked for and has no place on its page. Most of it is *About*'s,
        // once that page is drawn as the design has it.
        fun then(what: () -> Unit) = { menu = false; what() }
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Lines(foot = 15.dp) {
                Line(Modifier.step(34.dp), end = { Words(if (ended) "ended" else if (s.busy) "works" else "ready", color = paint.textDim) }) { Words(s.title(), strong = true, lines = 3) }
            }
            Hairline()
            Act("about this session", contextNote(model, s), leads = true, onClick = then { model.loadAbout(s); showUsage = true })
            Act("project", model.projects.of(s).ifEmpty { "none yet" }, icon = "project", onClick = then { askProject = true })
            if (model.conn.node(nodeId)?.let { it.connected && CHANGES_SERVICE in it.services } == true) Act("what it changed", leads = true, onClick = then(openChanges))
            Act("this machine", node, leads = true, onClick = then(openHealth))
            Act("find in it", icon = "find", onClick = then { find = ""; findAt = null })
            Act("wrap long lines", if (model.wrap) "on" else "off", onClick = { model.toggleWrap() })
            // For `claude --resume <id>` at a terminal; the rest of the session's
            // facts come with About (phase PHS-20261117-f22kxe item 19).
            Act("copy its id", icon = "copy", onClick = then {
                clipboard.setText(AnnotatedString(s.harnessSession))
                model.conn.say("Session id copied: ${s.harnessSession}")
            })
            Hairline()
            if (steered && !ended) Act("interrupt", "asks first", icon = "stop", onClick = then { confirmStop = true })
            // Onto a machine, this or another, in a directory there (ADR-0087).
            if (model.conn.nodes.any { it.connected && it.spawnRoots.isNotEmpty() }) Act("fork", "here, or to a machine", icon = "fork", onClick = then { forking = true })
            if (ended && model.resumable(s)) Act("resume", "in place", icon = "prompt", onClick = then { model.resume(s, "", openSession) })
            Hairline()
            if (!ended) Act("end the session", "asks first", icon = "close", bad = true, onClick = then { confirmKill = true })
            else Act("delete the session", "asks first", icon = "close", bad = true, onClick = then { confirmDelete = true })
        }
    }

    if (askProject) ProjectSheet(
        model.projects, model.projects.of(s), model.projects.choices(s.nodeId, s.cwd, s.gitBranch), "What this session belongs to: history and usage are kept by it.", dismiss = { askProject = false },
    ) { model.projects.give(listOf(s.nodeId to s.id), it) }

    if (pickMode) ModeSheet(modeOf(s), dismiss = { pickMode = false }) { m ->
        model.setPermissionMode(s, m)
        modeChanged = true
    }

    if (showUsage) {
        AboutSheet(model, v, s, node, ended, dismiss = { showUsage = false }) { clipboard.setText(AnnotatedString(s.id)) }
    }

    if (showShells) {
        ShellsSheet(model, s, dismiss = { showShells = false })
    }

    if (pickModel) {
        LaunchedEffect(Unit) { model.conn.loadModels() }
        ModelSheet(model.modelOf(s), model.conn.modelChoices(s.claudeToken), model.conn.claudeTokens.firstOrNull { it.name == s.claudeToken }, dismiss = { pickModel = false }) { m, e ->
            model.setModel(s, m, e)
            modelChanged = true
        }
    }

    if (forking) {
        val spawnable = model.conn.nodes.filter { it.connected && it.spawnRoots.isNotEmpty() }
        if (spawnable.isEmpty()) forking = false
        else ForkSheet(model, s, spawnable, dismiss = { forking = false }) { c ->
            forking = false
            val project = c.projectOr(s)
            model.fork(s, c.nodeId, c.cwd, c.prompt.text, c.llm, c.create, c.token) { id ->
                c.belongs(id, project, c.nodeId)
                openForked(c.nodeId, id)
            }
        }
    }

    if (confirmDelete) {
        DeleteDialog(dismiss = { confirmDelete = false }) {
            confirmDelete = false
            model.deleteSession(s) { back() }
        }
    }

    // What stands on the line goes in once it has stopped.
    val then = text.isNotBlank() || model.photosOf(s).isNotEmpty()
    // It may finish while this is asked: then there is nothing left to stop.
    LaunchedEffect(s.busy) { if (!s.busy) confirmStop = false }
    if (confirmStop) AsksFirst(
        "interrupt this turn?",
        "Claude stops where it is; what it has done stays, and the session waits for you." + if (then) " Your prompt goes in next." else "",
        keep = "let it work", go = if (then) "interrupt and send" else "interrupt it", dismiss = { confirmStop = false },
    ) {
        confirmStop = false
        when {
            // Photos ride on a prompt only: interrupt, then send it.
            model.photosOf(s).isNotEmpty() -> {
                model.interrupt(s, null)
                model.prompt(s, text.trim()) { text = "" }
            }
            text.isBlank() -> model.interrupt(s, null)
            else -> model.interrupt(s, text.trim()) { text = "" }
        }
    }

    if (confirmKill) AsksFirst(
        "end this session?",
        if (steered) "It stops at once. What was said stays."
        else "It was started outside saarthi: it gets SIGTERM, and a terminal it runs in ends its session. What was said stays.",
        keep = "keep it", go = "end it", dismiss = { confirmKill = false },
    ) { confirmKill = false; model.kill(s); back() }
}

/** Asks before a session is deleted from the hub for good (ADR-0065). */
@Composable
fun DeleteDialog(dismiss: () -> Unit, delete: () -> Unit) = AsksFirst(
    "delete this session?",
    "Its conversation is removed from the hub for good, and its machine cannot send it back. " +
        "Claude Code's own transcript on that machine stays, so `claude --resume` still works there.",
    keep = "keep it", go = "delete it", dismiss, delete,
)

/** A session's head: back, its title, what it works on and where, and the machine's seal. The
 *  title and the seal open what else can be asked of it. */
@Composable
private fun Head(title: String, where: String, machine: String, others: Int, off: Boolean, back: () -> Unit, more: () -> Unit, project: (() -> Unit)? = null) {
    val p = paint
    Box {
        // 80 and 100 on the page, whose content begins 46 down. The titles stop before the seal.
        Lines(Modifier.press("About this session, and what it can be asked", onClick = more), foot = 13.dp, hang = true) {
            Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }) { Words(title, Modifier.padding(end = 33.dp), strong = true, lines = if (enlarged || LocalNarrow.current) 2 else 1) }
            Line(Modifier.step(20.dp), sign = if (others > 0) ({ Waits(others) }) else null) { Words(where, Modifier.padding(end = 33.dp), color = p.textDim, lines = if (enlarged) 2 else 1) }
            if (project != null) Line(Modifier.step(24.dp).press("Say which project it belongs to", onClick = project), sign = { GlyphSign("project", p.textDim) }) { Words("which project is this?", color = p.textSoft) }
        }
        Seal(machine, 24.dp, Modifier.align(Alignment.TopEnd).padding(top = 39.dp * grown - 12.dp, end = Guide.Right), off = off)
        // The way back is the whole left end of the head.
        Box(Modifier.matchParentSize()) { Box(Modifier.width(64.dp).fillMaxHeight().press("Back", onClick = back).semantics { contentDescription = if (others > 0) "Back, $others others need you" else "Back" }) }
    }
}

/** How many other sessions need the person, under the way back, which leads to them: a session has
 *  no tabs to say it. The leaf lies a little out into the margin, so that the number at its tip keeps
 *  clear of the text. */
@Composable
private fun Waits(others: Int) = Row(Modifier.offset(x = (-6).dp)) {
    SignMark(Sign.NeedsYou, Modifier.beside().alignByBaseline())
    Words("$others", Modifier.padding(start = 3.dp).alignByBaseline(), color = paint.attention, strong = true)
}

/** The head while it searches: the words, which match is shown of how many, and the ways to the
 *  older and the newer one, around at the ends. */
@Composable
private fun FindHead(words: String, onWords: (String) -> Unit, count: Int, at: Int, go: (Int) -> Unit, close: () -> Unit) {
    val p = paint
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    var field by remember { mutableStateOf(TextFieldValue(words, TextRange(words.length))) }
    Lines(foot = 8.dp, hang = true) {
        Line(Modifier.step(34.dp), sign = { GlyphSign("find", p.text) }, end = {
            GlyphButton("close", "Stop searching", p.textSoft, after = Guide.Bearing, modifier = Modifier.beside(), onClick = close)
        }) { Writing(field, { field = it; onWords(it.text.replace("\n", "")) }, "find in this session", Modifier.focusRequester(focus), lines = 1) }
        Line(Modifier.step(25.dp), end = {
            Row(horizontalArrangement = Arrangement.spacedBy(17.dp)) {
                Quiet("older", "Older match", Modifier.padding(vertical = 8.dp)) { if (count > 1) go(at - 1) }
                Quiet("newer", "Newer match", Modifier.padding(vertical = 8.dp)) { if (count > 1) go(at + 1) }
            }
        }) { Words(if (words.trim().length < 2) "two letters or more" else if (count == 0) "none" else "${at + 1} of $count", color = p.textDim) }
    }
}

/** How full the session's context is, for the way to *About*. */
private fun contextNote(model: AgentsModel, s: SessionInfo): String =
    model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let { "${(it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt()}% full" }.orEmpty()
