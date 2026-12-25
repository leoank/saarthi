package me.leoank.saarthi

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import uniffi.saarthi_core.typedAnswer

/** One session: its requests waiting at the top, the conversation live, and a prompt
 *  box; interrupt when the session runs under `saarthi run` or was spawned, kill for any. */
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
    var confirmDelete by remember { mutableStateOf(false) }
    var forking by remember { mutableStateOf(false) }
    var pickModel by remember { mutableStateOf(false) }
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
    val tokensIn = v.usage.sumOf { it.inputTokens }
    val tokensOut = v.usage.sumOf { it.outputTokens }
    val cost = v.usage.sumOf { it.costUsd }

    CompositionLocalProvider(LocalWrap provides Wrap(model.wrap, model::toggleWrap)) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        if (find != null) {
                            val focus = remember { FocusRequester() }
                            LaunchedEffect(Unit) { focus.requestFocus() }
                            BasicTextField(
                                value = find.orEmpty(),
                                onValueChange = { find = it; findAt = null },
                                singleLine = true,
                                textStyle = MaterialTheme.typography.titleMedium.copy(color = MaterialTheme.colorScheme.onSurface),
                                cursorBrush = SolidColor(Flame.Core),
                                decorationBox = { field ->
                                    Box(contentAlignment = Alignment.CenterStart) {
                                        if (find.isNullOrEmpty()) {
                                            Text("Search this session", style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                        }
                                        field()
                                    }
                                },
                                modifier = Modifier.fillMaxWidth().focusRequester(focus),
                            )
                            return@TopAppBar
                        }
                        Column {
                            Text(s.title(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                listOf(
                                    if (s.gitBranch.isNotBlank()) "$node:${s.repo()}@${s.gitBranch}" else node,
                                    // The tailnet its machine's link came over (ADR-0076).
                                    model.conn.node(nodeId)?.tailnet?.let(::netLabel),
                                    when {
                                        ended -> "ended"
                                        model.pendingFor(s).isNotEmpty() -> "waiting for you"
                                        s.busy -> "working"
                                        else -> "idle"
                                    },
                                    when {
                                        s.wrapped -> "saarthi run"
                                        s.spawned && s.profile.isNotEmpty() -> "spawned in ${s.profile}"
                                        s.spawned -> "spawned"
                                        else -> "started outside saarthi"
                                    },
                                    model.contextOf(s)?.takeIf { it.maxTokens > 0uL }?.let {
                                        "context ${(it.usedTokens.toDouble() * 100 / it.maxTokens.toDouble()).roundToInt()}%"
                                    },
                                    if (tokensIn + tokensOut > 0uL) "${thousands(tokensIn)} in · ${thousands(tokensOut)} out" + (if (cost > 0.0) " · ${dollars(cost)}" else "") else null,
                                ).filterNotNull().joinToString(" · "),
                                style = MonoMeta,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    },
                    navigationIcon = { IconButton(onClick = back) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
                    actions = {
                        if (find != null) {
                            if (find.orEmpty().trim().length >= 2) {
                                Text(
                                    if (findCount == 0) "none" else "${(findAt ?: (findCount - 1)) + 1} of $findCount",
                                    style = MaterialTheme.typography.labelLarge,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            // Up to the older match, down to the newer, around at the ends.
                            val at = findAt ?: (findCount - 1)
                            IconButton(onClick = { findAt = (at - 1).mod(findCount.coerceAtLeast(1)) }, enabled = findCount > 1) {
                                Icon(Icons.Filled.KeyboardArrowUp, "Older match")
                            }
                            IconButton(onClick = { findAt = (at + 1).mod(findCount.coerceAtLeast(1)) }, enabled = findCount > 1) {
                                Icon(Icons.Filled.KeyboardArrowDown, "Newer match")
                            }
                            IconButton(onClick = { find = null }) { Icon(Icons.Filled.Close, "Stop searching") }
                            return@TopAppBar
                        }
                        IconButton(onClick = { find = ""; findAt = null }) { Icon(Icons.Filled.Search, "Search this session") }
                        WrapButton()
                        Box {
                            IconButton(onClick = { menu = true }) { Icon(Icons.Filled.MoreVert, "More") }
                            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                                DropdownMenuItem(text = { Text("About this session") }, onClick = { menu = false; model.loadAbout(s); showUsage = true })
                                if (model.conn.node(nodeId)?.let { it.connected && CHANGES_SERVICE in it.services } == true) {
                                    DropdownMenuItem(text = { Text("Changes") }, onClick = { menu = false; openChanges() })
                                }
                                DropdownMenuItem(text = { Text("Node health") }, onClick = { menu = false; openHealth() })
                                // For `claude --resume <id>` at a terminal; the rest of the session's
                                // facts come with About (phase PHS-20261117-f22kxe item 19).
                                DropdownMenuItem(
                                    text = { Text("Copy session id") },
                                    onClick = {
                                        menu = false
                                        clipboard.setText(AnnotatedString(s.harnessSession))
                                        model.conn.say("Session id copied: ${s.harnessSession}")
                                    },
                                )
                                if ((s.wrapped || s.spawned) && !ended) {
                                    DropdownMenuItem(
                                        text = { Text("Interrupt") },
                                        onClick = { menu = false; model.interrupt(s, null) },
                                    )
                                }
                                // Onto a machine, this or another, in a directory there (ADR-0087).
                                if (model.conn.nodes.any { it.connected && it.spawnRoots.isNotEmpty() }) {
                                    DropdownMenuItem(text = { Text("Fork to…") }, onClick = { menu = false; forking = true })
                                }
                                if (ended && model.resumable(s)) {
                                    DropdownMenuItem(
                                        text = { Text("Resume") },
                                        onClick = { menu = false; model.resume(s, "", openSession) },
                                    )
                                }
                                if (!ended) {
                                    DropdownMenuItem(
                                        text = { Text("Kill session", color = MaterialTheme.colorScheme.error) },
                                        onClick = { menu = false; confirmKill = true },
                                    )
                                } else {
                                    DropdownMenuItem(
                                        text = { Text("Delete session", color = MaterialTheme.colorScheme.error) },
                                        onClick = { menu = false; confirmDelete = true },
                                    )
                                }
                            }
                        }
                    },
                )
            },
            snackbarHost = { SnackbarHost(snackbar) },
            bottomBar = {
                if (!ended) {
                    val waiting = model.pendingFor(s)
                    // A single question waiting takes what is typed as its answer: an option's
                    // number, or the person's own words (phase PHS-20261117-f22kxe item 2).
                    val asked = waiting.singleOrNull()?.takeIf { typedAnswer(it, "1") != null }
                    Column {
                        // What waits on the person sits above the bar, not in the scroll.
                        val maxBody = (LocalConfiguration.current.screenHeightDp * 0.35f).dp
                        for (p in waiting) {
                            PendingCard(model, p, null, Modifier.padding(horizontal = 12.dp, vertical = 4.dp), maxBody = maxBody)
                        }
                        // A question its transcript shows open that the hub no longer holds
                        // (phase items 26 and 27).
                        val open = remember(v.version, v.rows) { v.view.openQuestion() }
                        if (waiting.isEmpty() && open != null) {
                            OpenQuestionCard(model, s, open, Modifier.padding(horizontal = 12.dp, vertical = 4.dp), maxBody = maxBody)
                        }
                        // Prompts the node holds until this turn ends, oldest first.
                        for (q in model.queueOf(s)) {
                            QueuedBubble(q, sendNow = { model.unqueue(s, q, true) }, discard = { model.unqueue(s, q, false) })
                        }
                        // The shells Claude runs in the background, as Claude Code counts them.
                        if (s.backgroundTasks.isNotEmpty()) {
                            ShellsStrip(s.backgroundTasks) { showShells = true }
                        }
                        PromptBar(
                            text, { text = it },
                            stoppable = s.wrapped || s.spawned,
                            busy = s.busy,
                            waiting = waiting.isNotEmpty(),
                            answering = asked != null,
                            outgoing = "${s.nodeId}/${s.id}" in model.outgoing,
                            modelInUse = model.modelOf(s),
                            mode = s.permissionMode,
                            suggestion = s.promptSuggestion,
                            // Switched where the node can: spawned, or under saarthi run.
                            pickMode = if ((s.wrapped || s.spawned) && !ended) ({ m -> model.setPermissionMode(s, m) }) else null,
                            // A session started outside saarthi run: shown, not switched.
                            pickModel = if (s.wrapped || s.spawned) ({ pickModel = true }) else null,
                            reconnecting = model.conn.reconnecting,
                            notSent = model.notSent["${s.nodeId}/${s.id}"],
                            photos = model.photosOf(s),
                            attachPhotos = { model.attach(s, it) },
                            detachPhoto = { model.detach(s, it) },
                            send = {
                                val answer = asked?.let { typedAnswer(it, text) }
                                if (asked != null && answer != null) {
                                    model.answer(asked, answer)
                                    text = ""
                                } else model.prompt(s, text.trim()) { text = "" }
                            },
                            stop = {
                                when {
                                    // Photos ride on a prompt only: interrupt, then send it.
                                    model.photosOf(s).isNotEmpty() -> {
                                        model.interrupt(s, null)
                                        model.prompt(s, text.trim()) { text = "" }
                                    }
                                    text.isBlank() -> model.interrupt(s, null)
                                    else -> model.interrupt(s, text.trim()) { text = "" }
                                }
                            },
                        )
                    }
                } else if (model.resumable(s)) {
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
            },
        ) { padding ->
            Column(Modifier.fillMaxSize().padding(padding)) {
                if (model.conn.reconnecting) {
                    Surface(color = MaterialTheme.colorScheme.errorContainer, modifier = Modifier.fillMaxWidth()) {
                        Caption("Reconnecting to ${model.conn.hubName}…", color = MaterialTheme.colorScheme.onErrorContainer)
                    }
                }
                if (ended) {
                    Surface(color = MaterialTheme.colorScheme.surfaceVariant, modifier = Modifier.fillMaxWidth()) {
                        Caption(
                            if (model.resumable(s)) "This session has ended · send a prompt to resume it here"
                            else "This session has ended"
                        )
                    }
                }
                // *Edit and resend* puts a prompt back in the bar, in place of what was there.
                Conversation(
                    model, v, s, Modifier.weight(1f), edit = { text = it },
                    find = find, findAt = findAt, found = { n -> findCount = n; if ((findAt ?: 0) >= n) findAt = null },
                )
            }
        }
    }

    if (showUsage) {
        AboutSheet(model, v, s, node, ended, dismiss = { showUsage = false }) { clipboard.setText(AnnotatedString(s.id)) }
    }

    if (showShells) {
        ShellsSheet(model, s, dismiss = { showShells = false })
    }

    if (pickModel) {
        LaunchedEffect(Unit) { model.conn.loadModels() }
        ModelPicker(model.modelOf(s), model.conn.modelChoices(s.claudeToken), dismiss = { pickModel = false }) { m, e ->
            pickModel = false
            model.setModel(s, m, e)
        }
    }

    if (forking) {
        val spawnable = model.conn.nodes.filter { it.connected && it.spawnRoots.isNotEmpty() }
        if (spawnable.isEmpty()) forking = false
        else NewSessionDialog(model, spawnable, model.conn.claudeTokens, dismiss = { forking = false }, forkOf = s) { to, cwd, prompt, m, create, _, _, token ->
            forking = false
            model.fork(s, to, cwd, prompt, m, create, token) { id -> openForked(to, id) }
        }
    }

    if (confirmDelete) {
        DeleteDialog(dismiss = { confirmDelete = false }) {
            confirmDelete = false
            model.deleteSession(s) { back() }
        }
    }

    if (confirmKill) {
        AlertDialog(
            onDismissRequest = { confirmKill = false },
            title = { Text("Kill this session?") },
            text = {
                Text(
                    if (s.wrapped || s.spawned) "Claude Code in ${s.cwd} is stopped at once. Nothing is saved beyond its transcript."
                    else "Claude Code in ${s.cwd} was started outside saarthi: it gets SIGTERM, and if it runs in a terminal, that terminal's session ends. Nothing is saved beyond its transcript."
                )
            },
            confirmButton = {
                TextButton(onClick = { confirmKill = false; model.kill(s); back() }) {
                    Text("Kill", color = MaterialTheme.colorScheme.error)
                }
            },
            dismissButton = { TextButton(onClick = { confirmKill = false }) { Text("Cancel") } },
        )
    }
}

/** Asks before a session is deleted from the hub for good (ADR-0065). */
@Composable
fun DeleteDialog(dismiss: () -> Unit, delete: () -> Unit) {
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text("Delete this session?") },
        text = {
            Text(
                "Its conversation is removed from the hub for good, and its machine cannot send it back. " +
                    "Claude Code's own transcript on that machine stays, so `claude --resume` still works there."
            )
        },
        confirmButton = { TextButton(onClick = delete) { Text("Delete", color = MaterialTheme.colorScheme.error) } },
        dismissButton = { TextButton(onClick = dismiss) { Text("Cancel") } },
    )
}
