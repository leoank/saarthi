package me.leoank.saarthi

import android.os.SystemClock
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
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import uniffi.saarthi_core.NodeInfo
import uniffi.saarthi_core.FolderTrust
import uniffi.saarthi_core.QuotaInfo
import uniffi.saarthi_core.SessionInfo
import uniffi.saarthi_core.folderSays
import uniffi.saarthi_core.quotaOfSession
import uniffi.saarthi_core.sessionWorking
import uniffi.saarthi_core.typedAnswer
import androidx.compose.foundation.layout.size
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.derivedStateOf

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
    /** Opens the one that started this session, or one that it started; back leads here again. */
    openKin: (SessionInfo) -> Unit = {},
) {
    // Opened by whoever came here (ADR-0076); it streams while this screen shows it.
    val v = model.opened(nodeId, sessionId) ?: return
    DisposableEffect(v) {
        model.shown(v)
        onDispose { model.hidden(v) }
    }
    // By what they say, and not anew with every word of another session.
    val live by remember(nodeId, sessionId) { derivedStateOf { model.conn.session(nodeId, sessionId) } }
    val s = live ?: v.session
    val ended = live == null
    val full by remember(nodeId, sessionId) { derivedStateOf { contextFull(model, live ?: v.session) } }
    // Those of them that run.
    val started by remember(sessionId) { derivedStateOf { model.conn.sessions.filter { it.launchedBy == "session:$sessionId" }.sortedBy { it.startedMs } } }
    val others by remember(nodeId, sessionId) { derivedStateOf { model.conn.pending.map { it.nodeId to it.sessionId }.distinct().count { it != nodeId to sessionId } } }
    val node = model.conn.node(nodeId)?.name ?: "node"
    var menu by remember { mutableStateOf(false) }
    var confirmKill by remember { mutableStateOf(false) }
    var confirmStop by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    var forking by remember { mutableStateOf(false) }
    var pickModel by remember { mutableStateOf(false) }
    var pickMode by remember { mutableStateOf(false) }
    var askProject by remember { mutableStateOf(false) }
    var trusting by remember { mutableStateOf(false) }
    var confirmAnew by remember { mutableStateOf(false) }
    val itsFolder = FolderAt(nodeId, s.cwd, s.harness)
    var showStarted by remember { mutableStateOf(false) }
    var showShells by remember { mutableStateOf(false) }
    var showUsage by remember { mutableStateOf(false) }
    // Search in this session: the words, null while not searching; which match is shown.
    var find by remember(nodeId, sessionId) { mutableStateOf(findFirst) }
    // Matches count from the oldest; null is the newest, where a search starts, so lines
    // arriving in a live session do not move the one shown.
    var findAt by remember(nodeId, sessionId) { mutableStateOf<Int?>(null) }
    var findCount by remember(nodeId, sessionId) { mutableStateOf(0) }
    val clipboard = LocalClipboardManager.current
    // The session's unsent draft is the model's: a prompt that is taken leaves it, whichever screen shows it by then.
    // Asked where it is needed: this page is not made anew with every letter.
    val text = remember(nodeId, sessionId) { { model.draft(nodeId, sessionId).text } }
    // What the hub has of it, typed here or on another client (item 7), again when the link is back.
    LaunchedEffect(nodeId, sessionId, model.conn.link == Link.Connected) { model.loadDraft(nodeId, sessionId) }
    // What was just switched is bright until the next reply has taken it.
    var modeChanged by remember(nodeId, sessionId, s.lastReply) { mutableStateOf(false) }
    var modelChanged by remember(nodeId, sessionId, s.lastReply) { mutableStateOf(false) }
    val steered = s.wrapped || s.spawned
    KeepQuotas(model.conn, s)
    val quota = if (ended) null else quotaOfSession(model.conn.quotas, s)
    // A prompt that resumes an ended session, on its way.
    var resuming by remember { mutableStateOf(false) }

    // Whom what is on the line was begun for. Words kept from before were a prompt.
    val addressed = remember { Addressed().also { it.typed(text(), null) } }
    val waiting = model.pendingFor(s).sortedBy { it.createdMs }
    // One request at a time, the oldest first, and a way to the others.
    var turned by remember { mutableStateOf<String?>(null) }
    val asking = waiting.firstOrNull { it.id == turned } ?: waiting.firstOrNull()
    // What is typed answers the one that is shown, where it can: an option's number, or the person's own
    // words (phase PHS-20261117-f22kxe item 2).
    val several = asking?.questions.orEmpty().takeIf { it.size > 1 }
    // Of several questions the one that is shown.
    val at = if (asking != null && several != null) model.reply(asking.id).at else 0
    val asked = asking?.takeIf { if (several != null) at < several.size else typedAnswer(it, "1") != null }
    val to = asked?.let { "${it.id}/$at" }
    fun write(words: String) { model.type(nodeId, sessionId, words); addressed.typed(words, to) }
    LaunchedEffect(text) { snapshotFlow { text().isEmpty() }.collect { if (it) addressed.typed("", null) } }
    val slash = remember(v) { SlashMenu() }
    // A question its transcript shows open that the hub no longer holds (phase items 26 and 27).
    val open by remember(v) { derivedStateOf { v.version; v.view.openQuestion() } }
    // With little height a request takes what else is there.
    val narrow = tightly()
    val asks = asking != null || open.isNotEmpty()
    val tight by remember(asks, narrow) { derivedStateOf { asks && narrow.value } }
    val low = lowly()
    // And so does the menu at a slash, unfolded too.
    val little = short()
    val tightly by remember(little, slash) { derivedStateOf { little.value && slash.open } }
    // A prompt that is to take the place of what is on the line.
    var instead by remember { mutableStateOf<String?>(null) }

    val reading = remember(v) { Reading() }
    val place = remember(v) { StepsPlace() }
    // The turn at which the sheet with the steps began.
    var sheet by remember(v) { mutableStateOf<ULong?>(null) }
    val beside = wide && model.stepsBeside
    // The agents' list, and the one whose conversation is open: over the talk, or in the pane beside it.
    var team by remember(v) { mutableStateOf(false) }
    var agent by rememberSaveable(nodeId, sessionId) { mutableStateOf<String?>(null) }
    val openAgent = { id: String -> if (wide) model.showStepsBeside(true); agent = id }
    // Hidden, the pane takes with it what it held.
    LaunchedEffect(beside) { if (wide && !beside) { agent = null; team = false } }
    Backs({ agent != null || beside && (team || showShells) }) { if (agent != null) agent = null else if (showShells) showShells = false else team = false }
    val turn = reading.turn

    CompositionLocalProvider(LocalWays provides reading.ways, LocalTeam provides remember(v.agents, s.cwd, openAgent) { Team(v.agents, s.cwd, open = openAgent) }) {
        val over = { agent != null && !beside }
        Row(Modifier.fillMaxSize().there { !over() }) {
        Box(Modifier.weight(1f)) { Half(alone = !beside) { Column(Modifier.fillMaxSize()) {
            Box(Modifier.comesOver()) { Later { if (find != null) FindHead(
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
                node, others, off = ended || model.conn.node(nodeId)?.connected != true, back = back, more = { menu = true }, tight = tight || tightly,
                quota = quota, lost = model.conn.lost(s), page = pageOf(nodeId, sessionId),
                // What changes how one goes on is said without being asked for.
                lines = listOfNotNull(
                    model.conn.whoBegan(s).ifEmpty { null }?.let { by -> val from = model.conn.starterOf(s); HeadLine("by another", "next".takeIf { from != null }, by, "Open the session that started it", go = from?.let { { openKin(it) } }) },
                    if (started.isEmpty()) null else started.count { model.pendingFor(it).isNotEmpty() }.let { ask ->
                        HeadLine(if (ask == 0) "${started.size} started" else "$ask of ${started.size} asks", "next", "started ${started.size} other" + if (started.size == 1) "" else "s", "Show those it started", hot = ask > 0, hotWords = false, end = if (ask == 0) "live" else if (ask == 1) "1 needs you" else "$ask need you") { showStarted = true }
                    },
                ) + unfollowedLines(model, s, { trusting = true }, if (!ended && s.caps.resume && (s.spawned || s.wrapped)) ({ confirmAnew = true }) else null) + listOfNotNull(
                    full?.takeIf { it >= FULL_CONTEXT && !ended }?.let { HeadLine("$it% full", "model", "its context is $it% full", "How full it is, and by what", hot = true) { model.loadAbout(s); showUsage = true } },
                    // Asked for quietly, and not while something waits on the person.
                    if (model.projects.of(s).isEmpty() && model.conn.appOf(s).isEmpty() && waiting.isEmpty()) HeadLine("no project", "project", "which project is this?", "Say which project it belongs to") { askProject = true } else null,
                ),
            ) }
            }
            Box(Modifier.weight(1f).comesOver().shuts(slash)) {
                // *Edit* puts a prompt back on the line, and asks before it takes the place of something.
                Later(2) {
                    Conversation(
                        model, v, s, Modifier, edit = { if (text().isBlank() || text() == it) write(it) else instead = it },
                        reading = reading, beside = if (beside) ({ place.asked = it }) else null,
                        steps = if (beside) null else ({ start -> if (wide) model.showStepsBeside(true) else sheet = start }),
                        find = find, findAt = findAt, found = { n -> findCount = n; if ((findAt ?: 0) >= n) findAt = null },
                        under = agent != null && !beside, up = slash.pane::up,
                    )
                }
                Notices(snackbar, Modifier.align(Alignment.TopCenter))
            }
            val rise = rememberRise()
            if (!ended) Column(Modifier.atMost { if (low.value || asking != null && model.reply(asking.id).grown) 1f else 0.75f }.rises(rise, asking?.id ?: open.firstOrNull()?.question, s.busy, slash.pane).rim(asks = waiting.isNotEmpty() || open.isNotEmpty()).held(rise)) {
                // What waits on the person stands over the line, not in the scroll, in the height that is left.
                val settling = remember { Settling(SystemClock::uptimeMillis) }
                settling.show(waiting.map { it.id } + asking?.id.orEmpty())
                if (asking != null) PendingCard(
                    model, asking, null, settling, Modifier.weight(1f, fill = false), bounded = true, prompt = asked != null, edge = true, from = s.launchedBy.startsWith("session:"),
                    others = (waiting.size - 1).takeIf { it > 0 }?.let { n -> n to { turned = waiting[(waiting.indexOf(asking) + 1) % waiting.size].id } },
                )
                if (waiting.isEmpty() && open.isNotEmpty()) OpenQuestionCard(model, s, open, Modifier.weight(1f, fill = false))
                Follows(slash, text, waiting.isEmpty() && open.isEmpty() && !model.conn.reconnecting) { runCatching { model.conn.connection?.commandsOf(s.id) }.getOrNull() }
                PromptBar(
                    text, { write(it) },
                    slash = slash,
                    controls = !tight,
                    stoppable = s.caps.interrupt,
                    busy = s.busy,
                    waiting = waiting.isNotEmpty() || open.isNotEmpty(),
                    answering = asked != null,
                    outgoing = "${s.nodeId}/${s.id}" in model.outgoing,
                    modelInUse = model.modelOf(s),
                    mode = modeOf(s),
                    suggestion = s.promptSuggestion,
                    // Shown, and switched where it can be.
                    pickMode = if (s.caps.modes.isNotEmpty()) ({ pickMode = true }) else null,
                    pickModel = if (s.caps.models) ({ pickModel = true }) else null,
                    modeChanged = modeChanged,
                    modelChanged = modelChanged,
                    reconnecting = model.conn.reconnecting,
                    notSent = model.notSent["${s.nodeId}/${s.id}"],
                    photos = model.photosOf(s),
                    attachPhotos = { model.attachFrom(s, it) },
                    detachPhoto = { model.detach(s, it) },
                    v = v,
                    waits = waitsNow(s)?.let { model.conn.whoWaits(it).orEmpty() },
                    unanswered = s.unanswered,
                    more = {
                        // Prompts the node holds until this turn ends, oldest first.
                        for (q in model.queueOf(s)) QueuedLine(q, sendNow = { model.unqueue(s, q, true) }, discard = { model.unqueue(s, q, false) })
                        // The agents that work, for whom Claude waits; not where it waits for the person.
                        if (model.pendingFor(s).isEmpty()) TeamLine(v.agents) { if (wide) model.showStepsBeside(true); agent = null; team = true }
                        // The shells Claude runs in the background, as Claude Code counts them.
                        if (s.backgroundTasks.isNotEmpty()) ShellsLine(s.backgroundTasks) { showShells = true }
                    },
                    send = {
                        val said = text()
                        val answer = asked?.let { typedAnswer(it, said) }
                        if (!addressed.may(to)) model.conn.say(if (several != null && asked != null) "This was begun for something else: send again to answer this question with it" else if (asked != null) "It asks something now: send again to answer it with this" else "The question is gone: send again to say this as a prompt")
                        else if (asked != null && several != null) { model.reply(asked.id).say(several, said); model.draftTaken(nodeId, sessionId, said) }
                        else if (asked != null && answer != null) model.answer(asked, answer) { model.draftTaken(nodeId, sessionId, said) }
                        else model.prompt(s, said.trim())
                    },
                    stop = { confirmStop = true },
                )
            } else if (model.resumable(s)) Column(Modifier.rises(rise, null, null).rim(asks = false).held(rise)) {
                // Sending resumes the session in place with the text as its next turn.
                PromptBar(
                    text, { write(it) },
                    stoppable = false,
                    busy = false,
                    waiting = false,
                    resuming = true,
                    outgoing = resuming,
                    mode = modeOf(s),
                    send = {
                        val said = text()
                        resuming = true
                        model.resume(s, said.trim(), { through -> resuming = false; if (through) model.draftTaken(nodeId, sessionId, said) }, openSession)
                    },
                    stop = {},
                )
            }
        } } }
        if (beside) {
            Box(Modifier.width(1.dp).fillMaxHeight().background(paint.rule))
            Box(Modifier.weight(1f)) { Half {
                val of = agent
                if (of != null) key(of) { AgentPage(model, v, s, of, beside, back = { agent = null }, open = openAgent) }
                else if (showShells) Column { ShellsList(model, s, Modifier.fillMaxSize(), steps = { showShells = false }) }
                else if (team) AgentsList(v.agents, openAgent, Modifier.fillMaxSize(), steps = { team = false })
                else if (turn != null) StepsList(model, v, turn, s.busy && !ended, place, Modifier.fillMaxSize(), team = if (v.agents.isEmpty()) null else ({ team = true }))
            } }
        }
        }
        // Over the talk, which keeps its place under it.
        When(over) { agent?.let { of -> key(of) { AgentPage(model, v, s, of, beside, back = { agent = null }, open = openAgent) } } }
        if (v.agents.isNotEmpty() && !beside) Sheet({ team = false }, { team && agent == null }, { team = true }) { AgentsList(v.agents, openAgent, if (v.agents.size > 6) Modifier.fillMaxHeight(0.92f) else Modifier) }
        When({ sheet != null && agent == null }) { sheet?.let { of -> Sheet({ sheet = null }) { StepsList(model, v, of, s.busy && !ended, place, Modifier.fillMaxHeight(0.92f)) { sheet = null } } } }
    }

    Sheet({ menu = false }, { menu }, { menu = true }) {
        // What a session can be asked for and has no place on its page. Most of it is *About*'s,
        // once that page is drawn as the design has it.
        fun then(what: () -> Unit) = { menu = false; what() }
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Lines(foot = 15.dp) {
                Line(Modifier.step(34.dp), end = { Words(if (ended) "ended" else if (sessionWorking(s)) "works" else "ready", color = paint.textDim) }) { Words(s.title(), strong = true, lines = 3) }
            }
            Hairline()
            Act("about this session", contextNote(model, s), leads = true, onClick = then { model.loadAbout(s); showUsage = true })
            Act("project", model.projects.of(s).ifEmpty { "none yet" }, icon = "project", onClick = then { askProject = true })
            if (model.conn.node(nodeId)?.let { it.connected && CHANGES_SERVICE in it.services } == true) Act("what it changed", leads = true, onClick = then(openChanges))
            Act("this machine", node, leads = true, onClick = then(openHealth))
            // Only where the folder brings something; what a session goes without is on its head.
            WhileShown { model.lookAt(itsFolder) }
            model.looked[itsFolder]?.folder?.takeIf { folderSays(it).isNotEmpty() }?.let {
                Act("its folder's settings", when (it.trust) { FolderTrust.GIVEN -> "trusted"; FolderTrust.CHANGED -> "changed"; else -> "left out" }, icon = "folder", onClick = then { trusting = true })
            }
            if (v.agents.isNotEmpty()) Act("agents", v.agents.count(::atWork).let { if (it > 0) "$it at work" else "${v.agents.size}" }, icon = "agent", onClick = then { if (wide) model.showStepsBeside(true); agent = null; team = true })
            Act("find in it", icon = "find", onClick = then { find = ""; findAt = null })
            Act("wrap long lines", if (model.wrap) "on" else "off", onClick = { model.toggleWrap() })
            // For `claude --resume <id>` at a terminal; the rest of the session's
            // facts come with About (phase PHS-20261117-f22kxe item 19).
            Act("copy its id", icon = "copy", onClick = then {
                clipboard.setText(AnnotatedString(s.harnessSession))
                model.conn.say("Session id copied: ${s.harnessSession}")
            })
            Hairline()
            if (s.caps.interrupt && !ended && s.busy) Act("interrupt", "asks first", icon = "stop", onClick = then { confirmStop = true })
            // Onto a machine, this or another, in a directory there (ADR-0087).
            if (s.caps.fork && model.conn.nodes.any { it.takes(s) }) Act("fork", "here, or to a machine", icon = "fork", onClick = then { forking = true })
            if (ended && model.resumable(s)) Act("resume", "in place", icon = "prompt", onClick = then { model.resume(s, "", forked = openSession) })
            Hairline()
            if (!ended) Act("end the session", "asks first", icon = "close", bad = true, onClick = then { confirmKill = true })
            else Act("delete the session", "asks first", icon = "close", bad = true, onClick = then { confirmDelete = true })
        }
    }

    When({ askProject }) {
        ProjectSheet(
            model.projects, model.projects.of(s), model.projects.choices(s.nodeId, s.cwd, s.gitBranch), "What this session belongs to: history and usage are kept by it.", dismiss = { askProject = false },
        ) { model.projects.give(listOf(s.nodeId to s.id), it) }
    }

    // Claude Code goes into *bypass* only where it was started in it; another agent does as saarthi says.
    val claudes = s.harness.isEmpty() || s.harness == "claude-code"
    var confirmBypass by remember { mutableStateOf(false) }
    if (s.caps.modes.isNotEmpty()) ModeSheet(modeOf(s), { it in s.caps.modes && (!claudes || it != "bypassPermissions") }, up = { pickMode }, dismiss = { pickMode = false }) { m ->
        if (m == "bypassPermissions") confirmBypass = true
        else {
            model.setPermissionMode(s, m) { modeChanged = it }
        }
    }
    When({ confirmBypass }) {
        AsksFirst(
            "let “${s.title()}” run everything?", "From here on no command and no change of it waits for you, until you switch it back.",
            keep = "keep it asking", go = "let it run", dismiss = { confirmBypass = false },
        ) {
            confirmBypass = false
            model.setPermissionMode(s, "bypassPermissions") { modeChanged = it }
        }
    }

    When({ showUsage }) {
        AboutSheet(model, v, s, node, ended, dismiss = { showUsage = false }) { clipboard.setText(AnnotatedString(s.id)) }
    }

    When({ trusting }) {
        TrustSheet(model, itsFolder, model.conn.node(nodeId)?.profiles?.firstOrNull { it.name == s.profile && it.sandboxed }?.name.orEmpty()) { trusting = false }
    }
    When({ confirmAnew }) {
        AsksFirst("start “${s.title()}” anew?", "What it is doing stops. It goes on with the same conversation, and with its folder's own settings.", keep = "let it go on", go = "start it anew", dismiss = { confirmAnew = false }) {
            confirmAnew = false
            model.anew(s)
        }
    }

    When({ showStarted }) {
        StartedSheet(model, started, dismiss = { showStarted = false }) { showStarted = false; openKin(it) }
    }

    // Also once none is left, as long as it is up.
    val shells by remember(s.backgroundTasks.isEmpty()) { derivedStateOf { s.backgroundTasks.isNotEmpty() || showShells } }
    if (shells && !beside) {
        ShellsSheet(model, s, { showShells }, { showShells = true }) { showShells = false }
    }

    if (s.caps.models) {
        val conn = model.conn
        LaunchedEffect(Unit) { snapshotFlow { pickModel }.collect { if (it) { Stir.still(); conn.loadSessionModels(s) } } }
        ModelSheet(model.modelOf(s), conn.sessionModels(s), conn.claudeTokens.firstOrNull { it.name == s.claudeToken }, up = { pickModel }, dismiss = { pickModel = false }) { m, e ->
            model.setModel(s, m, e)
            modelChanged = true
        }
    }

    if (forking) {
        val spawnable = model.conn.nodes.filter { it.takes(s) }
        if (spawnable.isEmpty()) forking = false
        else ForkSheet(model, s, spawnable, dismiss = { forking = false }) { c ->
            val node = c.nodeId
            c.starting = true
            // The sheet and what is written in it stay until the machine has taken it.
            model.fork(s, node, c.cwd, c.prompt.text, c.llm, c.create, c.token, c.labels(s), { c.starting = false }) { id ->
                forking = false
                openForked(node, id)
            }
        }
    }

    When({ confirmDelete }) {
        DeleteDialog(s.title(), dismiss = { confirmDelete = false }) {
            confirmDelete = false
            model.deleteSession(s) { back() }
        }
    }

    instead?.let { said ->
        AsksFirst("put this prompt on the line?", "What you have written there goes: “${text().trim().take(120)}”", keep = "keep what is there", go = "replace it", dismiss = { instead = null }) {
            instead = null
            write(said)
        }
    }

    // What stands on the line goes in once it has stopped, unless another prompt is still on its way.
    val then by remember(s.id) { derivedStateOf { interrupts(text(), model.photosOf(s).size, model.outgoing(s)) != Interrupts.Alone } }
    // It may finish while this is asked: then there is nothing left to stop.
    LaunchedEffect(s.busy) { if (!s.busy) confirmStop = false }
    When({ confirmStop }) {
        AsksFirst(
            "interrupt “${s.title()}”?",
            "It stops where it is; what it has done stays, and the session waits for you." + if (then) " Your prompt goes in next." else "",
            keep = "let it work", go = if (then) "interrupt and send" else "interrupt it", dismiss = { confirmStop = false },
        ) {
            confirmStop = false
            model.interrupt(s, text())
        }
    }

    When({ confirmKill }) {
        AsksFirst(
            "end “${s.title()}”?",
            if (steered) "It stops at once on $node. What was said stays."
            else "It was started outside saarthi: it gets SIGTERM, and a terminal it runs in on $node ends its session. What was said stays.",
            keep = "keep it", go = "end it", dismiss = { confirmKill = false },
        ) { confirmKill = false; model.kill(s); back() }
    }
}

/** *Back* within the session, asked for here alone. */
@Composable
private fun Backs(what: () -> Boolean, back: () -> Unit) = OnBack(what(), back)

/** Whether a session's copy can go there: to a machine, or to the app's own node it is on. */
private fun NodeInfo.takes(s: SessionInfo) = connected && spawnRoots.isNotEmpty() && (app.isEmpty() || id == s.nodeId)

/** At most a [part] of the height that is left: what was said before a request stays in sight over it. */
private fun Modifier.atMost(part: () -> Float) = layout { m, c ->
    val pane = m.measure(c.copy(minHeight = 0, maxHeight = (c.maxHeight * part()).toInt()))
    layout(pane.width, pane.height) { pane.place(0, 0) }
}

/** From here on, in hundredths, how full a session's context is stands in its head. */
private const val FULL_CONTEXT = 80

/** Asks before a session is deleted from the hub for good (ADR-0065). */
@Composable
fun DeleteDialog(title: String, dismiss: () -> Unit, delete: () -> Unit) = AsksFirst(
    "delete “$title”?",
    "Its conversation is removed from the hub for good, and its machine cannot send it back. " +
        "The agent's own transcript on that machine stays.",
    keep = "keep it", go = "delete it", dismiss, delete,
)

/** A session's head: back, its title, what it works on and where, and the machine's seal. The
 *  title and the seal open what else can be asked of it. */
@Composable
private fun Head(title: String, where: String, machine: String, others: Int, off: Boolean, back: () -> Unit, more: () -> Unit, tight: Boolean, page: String, quota: QuotaInfo?, lost: String?, lines: List<HeadLine>) {
    val p = paint
    // Three or more would each be too low for a finger: one line says them all, and opens them. What stops the session, or soon will, stays out.
    val folds = lines.size > 1 && lines.size + (if (quota != null) 1 else 0) + (if (lost != null) 1 else 0) >= 3
    var unfolded by rememberSaveable { mutableStateOf(false) }
    // Opened it may be higher than large letters leave room for.
    Box(if (folds && unfolded) Modifier.atMost { 0.5f }.verticalScroll(rememberScrollState()) else Modifier) {
        // 80 and 100 on the page, whose content begins 46 down. The titles stop before the seal.
        Lines(Modifier.press("About this session, and what it can be asked", onClick = more), foot = if (folds && !tight) 19.dp else 13.dp, hang = true) {
            Line(Modifier.step(34.dp), sign = { GlyphSign("back", p.text) }) { Words(title, Modifier.padding(end = 33.dp).titleOf(page), strong = true, lines = if (!tight && (enlarged || LocalNarrow.current)) 2 else 1) }
            if (!tight) {
                Line(Modifier.step(20.dp), sign = if (others > 0) ({ Waits(others) }) else null) { Words(where, Modifier.padding(end = 33.dp), color = p.textDim, lines = if (enlarged) 2 else 1) }
                if (quota != null) QuotaHead(quota)
                if (lost != null) Line(Modifier.step(24.dp), sign = { GlyphSign("account", p.bad) }) { Words("$lost is not yours to use any more", color = p.bad, lines = 2) }
                if (folds) Line(Modifier.step(34.dp).reach(if (unfolded) "Fold them" else "Show each") { unfolded = !unfolded }, sign = { GlyphSign(if (unfolded) "up" else "down", p.textSoft) }) {
                    Words(buildAnnotatedString { for ((i, l) in lines.withIndex()) { if (i > 0) append(", "); withStyle(SpanStyle(color = if (l.hot) p.attention else p.textSoft)) { append(l.short) } } }, color = p.textSoft, lines = if (enlarged) 3 else 2)
                }
                if (!folds || unfolded) for (l in lines) {
                    val color = if (l.hot && l.hotWords) p.attention else p.textSoft
                    Line(
                        Modifier.step(if (folds) 48.dp else 24.dp).then(if (l.go != null) Modifier.reach(l.label, onClick = l.go) else Modifier), sign = l.icon?.let { { GlyphSign(it, color) } },
                        end = if (l.end.isEmpty()) null else ({ Words(l.end, color = if (l.hot) p.attention else p.textDim) }),
                    ) { Words(l.words, color = if (l.strong) p.text else color, strong = l.strong, lines = 2) }
                }
            }
        }
        Seal(machine, 24.dp, Modifier.align(Alignment.TopEnd).padding(top = 39.dp * grown - 12.dp, end = Guide.Right), off = off)
        // The way back is the left end of the head, down to what opens there.
        Box(Modifier.size(64.dp, 58.dp * grown).press("Back", onClick = back).semantics { contentDescription = if (others > 0) "Back, $others others need you" else "Back" })
    }
}

/** A line of a session's head that leads somewhere: its words, and the [short] of them in the one line that three or more fold into.
 *  One that is [hot] needs the person, by its words or by what its [end] says. */
internal class HeadLine(val short: String, val icon: String?, val words: String, val label: String, val hot: Boolean = false, val hotWords: Boolean = true, val end: String = "", val strong: Boolean = false, val go: (() -> Unit)?)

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

/** How full the session's context is, in hundredths, once it has said. */
private fun contextFull(model: AgentsModel, s: SessionInfo): Int? =
    model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let { (it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt() }

private fun contextNote(model: AgentsModel, s: SessionInfo): String = contextFull(model, s)?.let { "$it% full" }.orEmpty()
